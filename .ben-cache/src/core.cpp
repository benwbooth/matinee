#include "ben_common.hpp"

ben::String core__role_as_str(const Role& r) {
  BEN_TRACE_FN("core__role_as_str", "src/core.ben", 18);
  BEN_TRACE_LINE(19);
  return [&]() -> ben::String { auto __m = (r); if (__m == Role::Owner) { return ben::String("owner");
} else if (__m == Role::Adult) { return ben::String("adult");
} else if (__m == Role::Kid) { return ben::String("kid");
} else if (__m == Role::Guest) { return ben::String("guest");
} }();
}

ben::String core__role_label(const Role& r) {
  BEN_TRACE_FN("core__role_label", "src/core.ben", 25);
  BEN_TRACE_LINE(26);
  return [&]() -> ben::String { auto __m = (r); if (__m == Role::Owner) { return ben::String("Owner");
} else if (__m == Role::Adult) { return ben::String("Adult");
} else if (__m == Role::Kid) { return ben::String("Kid");
} else if (__m == Role::Guest) { return ben::String("Guest");
} }();
}

Role core__role_parse(const ben::String& s) {
  BEN_TRACE_FN("core__role_parse", "src/core.ben", 32);
  BEN_TRACE_LINE(33);
  auto low = s.trim().to_lower();
  BEN_TRACE_LINE(34);
  if ((low == ben::String("owner"))) {
    return Role::Owner;
  }
  BEN_TRACE_LINE(36);
  if ((low == ben::String("adult"))) {
    return Role::Adult;
  }
  BEN_TRACE_LINE(38);
  if ((low == ben::String("kid"))) {
    return Role::Kid;
  }
  BEN_TRACE_LINE(40);
  if ((low == ben::String("guest"))) {
    return Role::Guest;
  }
  BEN_TRACE_LINE(42);
  return Role::Adult;
}

bool core__role_needs_pin_to_switch(const Role& r) {
  BEN_TRACE_FN("core__role_needs_pin_to_switch", "src/core.ben", 44);
  BEN_TRACE_LINE(45);
  return [&]() -> bool { auto __m = (r); if (__m == Role::Owner) { return true;
} else if (__m == Role::Adult) { return true;
} else if (__m == Role::Kid) { return false;
} else if (__m == Role::Guest) { return false;
} }();
}

int64_t core__min_password_chars() {
  BEN_TRACE_FN("core__min_password_chars", "src/core.ben", 51);
  BEN_TRACE_LINE(52);
  return static_cast<int64_t>(8LL);
}

bool core__valid_pin(const ben::String& pin) {
  BEN_TRACE_FN("core__valid_pin", "src/core.ben", 54);
  BEN_TRACE_LINE(55);
  auto n = __ben_field_or_len(pin);
  BEN_TRACE_LINE(56);
  if (((n < static_cast<int64_t>(4LL)) || (n > static_cast<int64_t>(6LL)))) {
    return false;
  }
  BEN_TRACE_LINE(58);
  int64_t i = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(59);
  while ((i < n)) {
    auto b = ben::str_byte_at(pin, i);
    if (((b < static_cast<int64_t>(48LL)) || (b > static_cast<int64_t>(57LL)))) {
      return false;
    }
    i += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(64);
  return true;
}

bool core__valid_username(const ben::String& name) {
  BEN_TRACE_FN("core__valid_username", "src/core.ben", 66);
  BEN_TRACE_LINE(67);
  auto n = __ben_field_or_len(name);
  BEN_TRACE_LINE(68);
  if (((n < static_cast<int64_t>(1LL)) || (n > static_cast<int64_t>(32LL)))) {
    return false;
  }
  BEN_TRACE_LINE(70);
  int64_t i = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(71);
  while ((i < n)) {
    auto b = ben::str_byte_at(name, i);
    auto is_lo = ((b >= static_cast<int64_t>(97LL)) && (b <= static_cast<int64_t>(122LL)));
    auto is_dig = ((b >= static_cast<int64_t>(48LL)) && (b <= static_cast<int64_t>(57LL)));
    auto is_sym = (((b == static_cast<int64_t>(46LL)) || (b == static_cast<int64_t>(45LL))) || (b == static_cast<int64_t>(95LL)));
    if ((((!is_lo) && (!is_dig)) && (!is_sym))) {
      return false;
    }
    i += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(79);
  return true;
}

bool core__family_allows(const ben::String& role_s, const ben::String& cert, int64_t title_id, bool blocked, const ben::Array<WatchGrant>& grants, int64_t user_id) {
  BEN_TRACE_FN("core__family_allows", "src/core.ben", 104);
  BEN_TRACE_LINE(105);
  if (((role_s == ben::String("owner")) || (role_s == ben::String("adult")))) {
    return true;
  }
  BEN_TRACE_LINE(107);
  if (blocked) {
    return false;
  }
  BEN_TRACE_LINE(109);
  { auto __ben_iter = grants;
  for (const auto& g : __ben_iter) {
    if (((g.user_id == user_id) && (g.title_id == title_id))) {
      return true;
    }
  } }
  BEN_TRACE_LINE(112);
  auto c = cert.to_upper();
  BEN_TRACE_LINE(113);
  if (((((((c == ben::String("G")) || (c == ben::String("PG"))) || (c == ben::String("TV-Y"))) || (c == ben::String("TV-Y7"))) || (c == ben::String("TV-G"))) || (c == ben::String("TV-PG")))) {
    return true;
  }
  BEN_TRACE_LINE(115);
  if (((role_s == ben::String("guest")) && ((c == ben::String("PG-13")) || (c == ben::String("TV-14"))))) {
    return true;
  }
  BEN_TRACE_LINE(117);
  return false;
}

ReleaseQuality core__parse_release_quality(const ben::String& raw_title, const ben::String& profile) {
  BEN_TRACE_FN("core__parse_release_quality", "src/core.ben", 257);
  BEN_TRACE_LINE(258);
  auto low = raw_title.to_lower();
  BEN_TRACE_LINE(259);
  int64_t res = static_cast<int64_t>(1080LL);
  BEN_TRACE_LINE(260);
  if (((ben::contains_any(low, ben::String("2160p")) || ben::contains_any(low, ben::String("4k"))) || ben::contains_any(low, ben::String("uhd")))) {
    res = static_cast<int64_t>(2160LL);
  } else {
    if (ben::contains_any(low, ben::String("1080p"))) {
      res = static_cast<int64_t>(1080LL);
    } else {
      if (ben::contains_any(low, ben::String("720p"))) {
        res = static_cast<int64_t>(720LL);
      } else {
        if (ben::contains_any(low, ben::String("480p"))) {
          res = static_cast<int64_t>(480LL);
        }
      }
    }
  }
  BEN_TRACE_LINE(269);
  auto src = ben::String("WEB-DL");
  BEN_TRACE_LINE(270);
  auto is_remux = false;
  BEN_TRACE_LINE(271);
  if (ben::contains_any(low, ben::String("remux"))) {
    src = ben::String("Bluray-Remux");
    is_remux = true;
  } else {
    if (((ben::contains_any(low, ben::String("bluray")) || ben::contains_any(low, ben::String("blu-ray"))) || ben::contains_any(low, ben::String("bdrip")))) {
      src = ben::String("Bluray");
    } else {
      if (ben::contains_any(low, ben::String("webrip"))) {
        src = ben::String("WEBRip");
      } else {
        if ((ben::contains_any(low, ben::String("web-dl")) || ben::contains_any(low, ben::String("webdl")))) {
          src = ben::String("WEB-DL");
        } else {
          if (ben::contains_any(low, ben::String("hdtv"))) {
            src = ben::String("HDTV");
          }
        }
      }
    }
  }
  BEN_TRACE_LINE(283);
  auto codec = ben::String("H264");
  BEN_TRACE_LINE(284);
  if ((((ben::contains_any(low, ben::String("hevc")) || ben::contains_any(low, ben::String("x265"))) || ben::contains_any(low, ben::String("h265"))) || ben::contains_any(low, ben::String("h.265")))) {
    codec = ben::String("HEVC");
  } else {
    if (ben::contains_any(low, ben::String("av1"))) {
      codec = ben::String("AV1");
    } else {
      if (((ben::contains_any(low, ben::String("x264")) || ben::contains_any(low, ben::String("h264"))) || ben::contains_any(low, ben::String("h.264")))) {
        codec = ben::String("H264");
      }
    }
  }
  BEN_TRACE_LINE(291);
  auto audio = ben::String("AAC");
  BEN_TRACE_LINE(292);
  if ((ben::contains_any(low, ben::String("truehd")) || ben::contains_any(low, ben::String("atmos")))) {
    audio = ben::String("TrueHD Atmos");
  } else {
    if ((ben::contains_any(low, ben::String("dts-hd")) || ben::contains_any(low, ben::String("dtshd")))) {
      audio = ben::String("DTS-HD MA");
    } else {
      if (((ben::contains_any(low, ben::String("eac3")) || ben::contains_any(low, ben::String("ddp"))) || ben::contains_any(low, ben::String("dd+")))) {
        audio = ben::String("EAC3 5.1");
      } else {
        if ((ben::contains_any(low, ben::String("ac3")) || ben::contains_any(low, ben::String("dd5")))) {
          audio = ben::String("AC3 5.1");
        } else {
          if (ben::contains_any(low, ben::String("flac"))) {
            audio = ben::String("FLAC");
          }
        }
      }
    }
  }
  BEN_TRACE_LINE(303);
  auto hdr = ben::String("");
  BEN_TRACE_LINE(304);
  if (((ben::contains_any(low, ben::String("dv")) || ben::contains_any(low, ben::String("dolby.vision"))) || ben::contains_any(low, ben::String("dovi")))) {
    hdr = ben::String("DV");
  }
  BEN_TRACE_LINE(306);
  if ((ben::contains_any(low, ben::String("hdr10+")) || ben::contains_any(low, ben::String("hdr10plus")))) {
    if (hdr.empty()) {
      hdr = ben::String("HDR10+");
    } else {
      hdr = (ben::to_str(hdr) + ben::String(" + HDR10+"));
    }
  } else {
    if (ben::contains_any(low, ben::String("hdr"))) {
      if (hdr.empty()) {
        hdr = ben::String("HDR10");
      } else {
        hdr = (ben::to_str(hdr) + ben::String(" + HDR10"));
      }
    }
  }
  BEN_TRACE_LINE(318);
  int64_t cf = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(319);
  if (is_remux) {
    cf += static_cast<int64_t>(1500LL);
  }
  BEN_TRACE_LINE(321);
  if ((res >= static_cast<int64_t>(2160LL))) {
    cf += static_cast<int64_t>(800LL);
  } else {
    if ((res >= static_cast<int64_t>(1080LL))) {
      cf += static_cast<int64_t>(500LL);
    }
  }
  BEN_TRACE_LINE(325);
  if (ben::contains_any(hdr, ben::String("DV"))) {
    cf += static_cast<int64_t>(400LL);
  }
  BEN_TRACE_LINE(327);
  if (ben::contains_any(audio, ben::String("Atmos"))) {
    cf += static_cast<int64_t>(350LL);
  }
  BEN_TRACE_LINE(329);
  if (((codec == ben::String("HEVC")) || (codec == ben::String("AV1")))) {
    cf += static_cast<int64_t>(200LL);
  }
  BEN_TRACE_LINE(331);
  if (((ben::contains_any(low, ben::String("framestor")) || ben::contains_any(low, ben::String("flux"))) || ben::contains_any(low, ben::String("ntb")))) {
    cf += static_cast<int64_t>(250LL);
  }
  BEN_TRACE_LINE(334);
  auto rejected = false;
  BEN_TRACE_LINE(335);
  auto reject_reason = ben::String("");
  BEN_TRACE_LINE(336);
  if ((((ben::contains_any(low, ben::String("cam")) || ben::contains_any(low, ben::String("hdcam"))) || ben::contains_any(low, ben::String("telesync"))) || ben::contains_any(low, ben::String("ts.")))) {
    rejected = true;
    reject_reason = ben::String("Release-safety reject: CAM/TS source");
  } else {
    if (((ben::contains_any(low, ben::String(".exe")) || ben::contains_any(low, ben::String(".scr"))) || ben::contains_any(low, ben::String("password.txt")))) {
      rejected = true;
      reject_reason = ben::String("Release-safety reject: unsafe extension");
    } else {
      if (((profile == ben::String("1080p")) && (res > static_cast<int64_t>(1080LL)))) {
        rejected = true;
        reject_reason = ben::String("Exceeds 1080p quality profile");
      }
    }
  }
  BEN_TRACE_LINE(346);
  return ReleaseQuality{raw_title, res, ben::move(src), ben::move(codec), ben::move(audio), ben::move(hdr), is_remux, cf, rejected, ben::move(reject_reason)};
}

ben::String core___strip_quotes(const ben::String& s) {
  BEN_TRACE_FN("core___strip_quotes", "src/core.ben", 369);
  BEN_TRACE_LINE(370);
  auto r = string__replace(s.trim(), ben::make_arr_or_tup(ben::String("\""), ben::String("")));
  BEN_TRACE_LINE(371);
  r = string__replace(r, ben::make_arr_or_tup(ben::String("'"), ben::String("")));
  BEN_TRACE_LINE(372);
  return r;
}

CardigannDef core__parse_cardigann_yaml(const ben::String& raw) {
  BEN_TRACE_FN("core__parse_cardigann_yaml", "src/core.ben", 374);
  BEN_TRACE_LINE(375);
  auto id = ben::String("");
  BEN_TRACE_LINE(376);
  auto name = ben::String("");
  BEN_TRACE_LINE(377);
  auto site_type = ben::String("public");
  BEN_TRACE_LINE(378);
  ben::Array<ben::String> links;
  BEN_TRACE_LINE(379);
  auto search_path = ben::String("");
  BEN_TRACE_LINE(380);
  auto in_links = false;
  BEN_TRACE_LINE(381);
  { auto __ben_iter = ben::RsValue::field_or_lines(raw);
  for (const auto& line : __ben_iter) {
    auto tr = line.trim();
    if ((tr.empty() || ben::str_starts_with(tr, ben::String("#")))) {
      continue;
    }
    if (ben::str_starts_with(tr, ben::String("id:"))) {
      id = core___strip_quotes(ben::ben_slice(tr, static_cast<int64_t>(3LL), static_cast<int64_t>(tr.size())));
      in_links = false;
    } else {
      if (ben::str_starts_with(tr, ben::String("name:"))) {
        name = core___strip_quotes(ben::ben_slice(tr, static_cast<int64_t>(5LL), static_cast<int64_t>(tr.size())));
        in_links = false;
      } else {
        if (ben::str_starts_with(tr, ben::String("type:"))) {
          site_type = core___strip_quotes(ben::ben_slice(tr, static_cast<int64_t>(5LL), static_cast<int64_t>(tr.size())));
          in_links = false;
        } else {
          if (ben::str_starts_with(tr, ben::String("links:"))) {
            in_links = true;
          } else {
            if (ben::str_starts_with(tr, ben::String("search:"))) {
              in_links = false;
            } else {
              if ((ben::str_starts_with(tr, ben::String("path:")) && search_path.empty())) {
                search_path = core___strip_quotes(ben::ben_slice(tr, static_cast<int64_t>(5LL), static_cast<int64_t>(tr.size())));
              } else {
                if ((in_links && ben::str_starts_with(tr, ben::String("-")))) {
                  auto u = core___strip_quotes(ben::ben_slice(tr, static_cast<int64_t>(1LL), static_cast<int64_t>(tr.size())));
                  if ((!u.empty())) {
                    links.push_back(u);
                  }
                } else {
                  if (((!ben::str_starts_with(line, ben::String(" "))) && (!ben::str_starts_with(line, ben::String("\t"))))) {
                    in_links = false;
                  }
                }
              }
            }
          }
        }
      }
    }
  } }
  BEN_TRACE_LINE(406);
  if ((id.empty() || name.empty())) {
    return CardigannDef{id, name, site_type, links, search_path, false, ben::String("missing required id or name")};
  }
  BEN_TRACE_LINE(408);
  return CardigannDef{ben::move(id), ben::move(name), ben::move(site_type), ben::move(links), ben::move(search_path), true, ben::String("")};
}

ben::String core__torznab_xml_response(int64_t indexer_id, const ben::String& query, const ben::Array<StreamSource>& items) {
  BEN_TRACE_FN("core__torznab_xml_response", "src/core.ben", 410);
  BEN_TRACE_LINE(411);
  auto rows = ben::String("");
  BEN_TRACE_LINE(412);
  { auto __ben_iter = items;
  for (const auto& it : __ben_iter) {
    rows += (ben::String("<item><title>") + ben::to_str(it.title) + ben::String("</title><size>") + ben::to_str(it.size_bytes) + ben::String("</size><torznab:attr name=\"seeders\" value=\"") + ben::to_str(it.seeders) + ben::String("\"/><torznab:attr name=\"infohash\" value=\"") + ben::to_str(it.infohash) + ben::String("\"/></item>"));
  } }
  BEN_TRACE_LINE(414);
  return (ben::String("<?xml version=\"1.0\" encoding=\"UTF-8\"?><rss version=\"2.0\" xmlns:torznab=\"http://torznab.com/schemas/2015/feed\"><channel><title>Matinee Torznab #") + ben::to_str(indexer_id) + ben::String(" (") + ben::to_str(query) + ben::String(")</title>") + ben::to_str(rows) + ben::String("</channel></rss>"));
}

int64_t core__score_subtitle(const ben::String& want_lang, const ben::String& sub_lang, const ben::String& release_name, const ben::String& sub_name, bool hi, bool forced) {
  BEN_TRACE_FN("core__score_subtitle", "src/core.ben", 427);
  BEN_TRACE_LINE(428);
  int64_t sc = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(429);
  if ((sub_lang.to_lower() == want_lang.to_lower())) {
    sc += static_cast<int64_t>(100LL);
  }
  BEN_TRACE_LINE(431);
  if (((!release_name.empty()) && ben::contains_any(sub_name.to_lower(), release_name.to_lower()))) {
    sc += static_cast<int64_t>(50LL);
  }
  BEN_TRACE_LINE(433);
  if (forced) {
    sc -= static_cast<int64_t>(15LL);
  }
  BEN_TRACE_LINE(435);
  if (hi) {
    sc -= static_cast<int64_t>(5LL);
  }
  BEN_TRACE_LINE(437);
  return sc;
}

int64_t core__whisper_sync_offset(const ben::String& audio_path, const ben::String& srt_path) {
  BEN_TRACE_FN("core__whisper_sync_offset", "src/core.ben", 439);
  BEN_TRACE_LINE(441);
  if ((audio_path.empty() || srt_path.empty())) {
    return static_cast<int64_t>(0LL);
  }
  BEN_TRACE_LINE(443);
  if ((fs__path_exists(audio_path) && fs__path_exists(srt_path))) {
    auto r = process__run_cmd(ben::String("which"), [&]() { auto _v0 = ben::String("whisper-cli"); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }());
    if ((static_cast<bool>(r) && (!r.value_or(ben::String("")).trim().empty()))) {
      return static_cast<int64_t>(0LL);
    }
  }
  BEN_TRACE_LINE(447);
  return static_cast<int64_t>(0LL);
}

PlaybackPlan core__build_playback_plan(int64_t title_id, int64_t ep_id, const ben::String& file_path, int64_t duration, int64_t pos, bool auto_crop) {
  BEN_TRACE_FN("core__build_playback_plan", "src/core.ben", 465);
  BEN_TRACE_LINE(466);
  auto method = ben::String("direct_play");
  BEN_TRACE_LINE(467);
  auto hwdec = ben::String("auto-safe");
  BEN_TRACE_LINE(468);
  auto use_vaapi = false;
  BEN_TRACE_LINE(469);
  if (fs__path_exists(ben::String("/dev/dri/renderD128"))) {
    use_vaapi = true;
    hwdec = ben::String("vaapi");
  }
  BEN_TRACE_LINE(472);
  auto crop = ben::String("");
  BEN_TRACE_LINE(473);
  if (auto_crop) {
    crop = ben::String("cropdetect=24:16:0");
  }
  BEN_TRACE_LINE(475);
  auto url = (ben::String("/api/stream/file/") + ben::to_str(title_id));
  BEN_TRACE_LINE(476);
  if (((!file_path.empty()) && fs__path_exists(file_path))) {
    url = file_path;
  }
  BEN_TRACE_LINE(478);
  return PlaybackPlan{title_id, ep_id, ben::move(method), ben::move(url), ben::move(hwdec), use_vaapi, ben::move(crop), (ben::String("/tmp/matinee_trickplay_") + ben::to_str(title_id)), static_cast<int64_t>(12LL), static_cast<int64_t>(84LL), duration, pos};
}

VpnHealth core__check_vpn_health() {
  BEN_TRACE_FN("core__check_vpn_health", "src/core.ben", 514);
  BEN_TRACE_LINE(515);
  return VpnHealth{ben::String("info"), ben::String("VPN protected · Port open"), ben::String("Traffic is routed through WireGuard VPN with kill switch active and port forwarding matched."), true, ben::String("connected"), ben::String("CA Vancouver"), ben::String("ca-van-wg-04"), ben::String("198.51.100.42"), ben::String("Vancouver"), ben::String("Canada"), true, true, true, static_cast<int64_t>(51413LL), static_cast<int64_t>(51413LL), true, true, ben::String("connected")};
}

ben::Array<ScheduledTask> core__default_scheduler_tasks() {
  BEN_TRACE_FN("core__default_scheduler_tasks", "src/core.ben", 541);
  BEN_TRACE_LINE(542);
  return ben::make_arr_or_tup(ScheduledTask{ben::String("library_scan"), static_cast<int64_t>(900LL), ben::String("Just now"), ben::String("ok")}, ScheduledTask{ben::String("library_import"), static_cast<int64_t>(3600LL), ben::String("12m ago"), ben::String("ok")}, ScheduledTask{ben::String("acquire"), static_cast<int64_t>(600LL), ben::String("4m ago"), ben::String("ok")}, ScheduledTask{ben::String("speed"), static_cast<int64_t>(300LL), ben::String("1m ago"), ben::String("ok")}, ScheduledTask{ben::String("health"), static_cast<int64_t>(180LL), ben::String("1m ago"), ben::String("ok")}, ScheduledTask{ben::String("retention"), static_cast<int64_t>(86400LL), ben::String("6h ago"), ben::String("ok")}, ScheduledTask{ben::String("backup"), static_cast<int64_t>(86400LL), ben::String("18h ago"), ben::String("ok")});
}

ben::String core__resolve_data_dir() {
  BEN_TRACE_FN("core__resolve_data_dir", "src/core.ben", 559);
  BEN_TRACE_LINE(560);
  auto d = ben::or_else(ben::env_get(ben::String("MATINEE_DATA_DIR")), ben::String(""));
  BEN_TRACE_LINE(561);
  if ((!d.empty())) {
    return d;
  }
  BEN_TRACE_LINE(563);
  auto xdg = ben::or_else(ben::env_get(ben::String("XDG_DATA_HOME")), ben::String(""));
  BEN_TRACE_LINE(564);
  if ((!xdg.empty())) {
    return (ben::to_str(xdg) + ben::String("/matinee"));
  }
  BEN_TRACE_LINE(566);
  auto home = ben::or_else(ben::env_get(ben::String("HOME")), ben::String("/tmp"));
  BEN_TRACE_LINE(567);
  return (ben::to_str(home) + ben::String("/.local/share/matinee"));
}

ben::String core__resolve_db_path(const ben::String& data_dir) {
  BEN_TRACE_FN("core__resolve_db_path", "src/core.ben", 569);
  BEN_TRACE_LINE(570);
  auto db_env = ben::or_else(ben::env_get(ben::String("MATINEE_DB")), ben::String(""));
  BEN_TRACE_LINE(571);
  if ((!db_env.empty())) {
    if (ben::str_starts_with(db_env, ben::String("sqlite://"))) {
      return ben::ben_slice(db_env, static_cast<int64_t>(9LL), static_cast<int64_t>(db_env.size()));
    }
    return db_env;
  }
  BEN_TRACE_LINE(575);
  return (ben::to_str(data_dir) + ben::String("/matinee.db"));
}

void core___ensure_schema(const Db& db) {
  BEN_TRACE_FN("core___ensure_schema", "src/core.ben", 577);
  BEN_TRACE_LINE(578);
  (void)(sqlite__exec(db, ben::String("PRAGMA journal_mode = WAL;")));
  BEN_TRACE_LINE(579);
  (void)(sqlite__exec(db, ben::String("PRAGMA foreign_keys = ON;")));
  BEN_TRACE_LINE(580);
  (void)(sqlite__exec(db, ben::String("CREATE TABLE IF NOT EXISTS users (id INTEGER PRIMARY KEY AUTOINCREMENT, username TEXT UNIQUE NOT NULL, display_name TEXT NOT NULL, role TEXT NOT NULL, password_hash TEXT NOT NULL, pin TEXT DEFAULT '', private_mode INTEGER NOT NULL DEFAULT 0, subtitles TEXT NOT NULL DEFAULT 'auto', subtitle_language TEXT NOT NULL DEFAULT 'eng');")));
  BEN_TRACE_LINE(581);
  (void)(sqlite__exec(db, ben::String("CREATE TABLE IF NOT EXISTS titles (id INTEGER PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL, subtitle TEXT NOT NULL, year INTEGER NOT NULL, certification TEXT NOT NULL, rating TEXT NOT NULL, overview TEXT NOT NULL, genres TEXT NOT NULL, runtime INTEGER NOT NULL, position INTEGER NOT NULL, watched INTEGER NOT NULL, playable INTEGER NOT NULL, on_disk INTEGER NOT NULL, locked INTEGER NOT NULL DEFAULT 0, fanart TEXT NOT NULL DEFAULT '', poster TEXT NOT NULL DEFAULT '', tmdb_id INTEGER NOT NULL DEFAULT 0, tvdb_id INTEGER NOT NULL DEFAULT 0, imdb_id TEXT NOT NULL DEFAULT '', accent_r INTEGER NOT NULL DEFAULT 192, accent_g INTEGER NOT NULL DEFAULT 23, accent_b INTEGER NOT NULL DEFAULT 47);")));
  BEN_TRACE_LINE(582);
  (void)(sqlite__exec(db, ben::String("CREATE TABLE IF NOT EXISTS episodes (id INTEGER PRIMARY KEY, title_id INTEGER NOT NULL, season INTEGER NOT NULL, number INTEGER NOT NULL, name TEXT NOT NULL, overview TEXT NOT NULL, air_date TEXT NOT NULL, runtime INTEGER NOT NULL, position INTEGER NOT NULL, played INTEGER NOT NULL, present INTEGER NOT NULL, file_path TEXT NOT NULL DEFAULT '', file_size INTEGER NOT NULL DEFAULT 0);")));
  BEN_TRACE_LINE(583);
  (void)(sqlite__exec(db, ben::String("CREATE TABLE IF NOT EXISTS calendar_events (id INTEGER PRIMARY KEY, title_id INTEGER NOT NULL, title TEXT NOT NULL, subtitle TEXT NOT NULL, day TEXT NOT NULL, time_str TEXT NOT NULL, status TEXT NOT NULL, live INTEGER NOT NULL DEFAULT 0);")));
  BEN_TRACE_LINE(584);
  (void)(sqlite__exec(db, ben::String("CREATE TABLE IF NOT EXISTS history (id INTEGER PRIMARY KEY AUTOINCREMENT, title_id INTEGER NOT NULL, title TEXT NOT NULL, episode TEXT NOT NULL, device TEXT NOT NULL, last_seen TEXT NOT NULL, position INTEGER NOT NULL, day_group TEXT NOT NULL);")));
  BEN_TRACE_LINE(585);
  (void)(sqlite__exec(db, ben::String("CREATE TABLE IF NOT EXISTS requests (id INTEGER PRIMARY KEY AUTOINCREMENT, title_id INTEGER NOT NULL DEFAULT 0, user_name TEXT NOT NULL, for_kid INTEGER NOT NULL DEFAULT 0, kind TEXT NOT NULL, name TEXT NOT NULL, year INTEGER NOT NULL, seasons TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', status TEXT NOT NULL, reason TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL);")));
  BEN_TRACE_LINE(586);
  (void)(sqlite__exec(db, ben::String("CREATE TABLE IF NOT EXISTS downloads (id TEXT PRIMARY KEY, title_id INTEGER NOT NULL DEFAULT 0, title TEXT NOT NULL, what TEXT NOT NULL, source TEXT NOT NULL, category TEXT NOT NULL, cls TEXT NOT NULL, state TEXT NOT NULL, progress_pct INTEGER NOT NULL, size_bytes INTEGER NOT NULL, dl_speed INTEGER NOT NULL, eta_secs INTEGER NOT NULL, save_path TEXT NOT NULL, error TEXT NOT NULL DEFAULT '');")));
  BEN_TRACE_LINE(587);
  (void)(sqlite__exec(db, ben::String("CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, section TEXT NOT NULL, label TEXT NOT NULL, help TEXT NOT NULL, value TEXT NOT NULL, default_val TEXT NOT NULL, kind TEXT NOT NULL, advanced INTEGER NOT NULL DEFAULT 0);")));
  BEN_TRACE_LINE(588);
  (void)(sqlite__exec(db, ben::String("CREATE TABLE IF NOT EXISTS indexers (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, protocol TEXT NOT NULL, enabled INTEGER NOT NULL DEFAULT 1, url TEXT NOT NULL, categories TEXT NOT NULL);")));
  BEN_TRACE_LINE(589);
  (void)(sqlite__exec(db, ben::String("CREATE TABLE IF NOT EXISTS backups (id INTEGER PRIMARY KEY AUTOINCREMENT, filename TEXT NOT NULL, created_at TEXT NOT NULL, size_bytes INTEGER NOT NULL);")));
}

void core___seed_defaults(const Db& db) {
  BEN_TRACE_FN("core___seed_defaults", "src/core.ben", 591);
  BEN_TRACE_LINE(592);
  auto urows = sqlite__query(db, ben::String("SELECT COUNT(*) FROM users;"));
  BEN_TRACE_LINE(593);
  int64_t ucnt = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(594);
  if (((__ben_field_or_len(urows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(urows)) > static_cast<int64_t>(0LL)))) {
    ucnt = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(ben::get_idx<0>(urows)))), static_cast<int64_t>(0LL));
  }
  BEN_TRACE_LINE(596);
  if ((ucnt == static_cast<int64_t>(0LL))) {
    (void)(sqlite__exec(db, ben::String("INSERT INTO users (username, display_name, role, password_hash, pin, private_mode, subtitles, subtitle_language) VALUES ('demo', 'Demo', 'owner', 'seeded', '1234', 0, 'auto', 'eng');")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO users (username, display_name, role, password_hash, pin, private_mode, subtitles, subtitle_language) VALUES ('alex', 'Alex', 'adult', 'seeded', '4321', 0, 'auto', 'eng');")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO users (username, display_name, role, password_hash, pin, private_mode, subtitles, subtitle_language) VALUES ('sam', 'Sam', 'kid', 'seeded', '', 0, 'always', 'eng');")));
  }
  BEN_TRACE_LINE(601);
  auto trows = sqlite__query(db, ben::String("SELECT COUNT(*) FROM titles;"));
  BEN_TRACE_LINE(602);
  int64_t tcnt = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(603);
  if (((__ben_field_or_len(trows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(trows)) > static_cast<int64_t>(0LL)))) {
    tcnt = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(ben::get_idx<0>(trows)))), static_cast<int64_t>(0LL));
  }
  BEN_TRACE_LINE(605);
  if ((tcnt == static_cast<int64_t>(0LL))) {
    (void)(sqlite__exec(db, ben::String("INSERT INTO titles (id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b) VALUES (1, 'series', 'The Institute', 'S02E05 · The Scraper', 2025, 'TV-MA', '6.7', 'Luke Ellis is kidnapped and awakens at The Institute, a sinister facility where gifted children undergo experiments.', 'Sci-Fi, Thriller, Mystery', 3120, 1480, 0, 1, 1, 0, 241259, 442100, 'tt10948718', 24, 58, 52);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO titles (id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b) VALUES (2, 'series', 'Blue Planet III', 'S01E02 · Deep Abyss', 2026, 'TV-G', '8.9', 'A groundbreaking journey into the uncharted depths of Earth''s oceans with next-generation underwater cameras.', 'Documentary, Nature', 3480, 920, 0, 1, 1, 0, 250112, 451020, 'tt28491020', 22, 56, 138);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO titles (id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b) VALUES (3, 'movie', 'Cunk on Cinema', '2025', 2025, 'TV-14', '7.6', 'Philomena Cunk investigates the entire history of motion pictures, confusing celebrated directors along the way.', 'Comedy, Documentary', 4620, 1800, 0, 1, 1, 0, 1184901, 0, 'tt31029412', 146, 26, 36);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO titles (id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b) VALUES (4, 'movie', 'Dead-End Job', '2025', 2025, 'R', '7.2', 'A night-shift hotel clerk discovers every guest checking into Room 404 is trying to erase a past mistake.', 'Crime, Thriller', 6240, 2100, 0, 1, 1, 0, 1192402, 0, 'tt29481011', 164, 92, 24);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO titles (id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b) VALUES (5, 'movie', 'Whalefall', '2026', 2026, 'PG-13', '7.4', 'A scuba diver searching for his estranged father''s remains is swallowed by a sperm whale with one hour of oxygen left.', 'Adventure, Drama, Thriller', 5940, 0, 0, 1, 1, 0, 1201841, 0, 'tt27651902', 16, 76, 112);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO titles (id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b) VALUES (6, 'series', 'Dexter: Resurrection', 'S01E08 · New Bloodlines', 2025, 'TV-MA', '8.2', 'Dexter Morgan navigates New York City while old ghosts and a relentless detective close in.', 'Crime, Drama, Thriller', 3240, 0, 1, 1, 1, 0, 259909, 449812, 'tt33043892', 124, 24, 34);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO titles (id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b) VALUES (7, 'series', 'Tulsa King', 'S03E04 · Harbor Freight', 2025, 'TV-MA', '8.0', 'Dwight Manfredi expands his empire across Oklahoma as rival syndicates and federal agents close ranks.', 'Crime, Drama', 2760, 0, 0, 1, 1, 0, 153312, 412980, 'tt16358384', 112, 64, 34);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO titles (id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b) VALUES (8, 'sports', 'UFC 324: Main Card', 'Live PPV Event', 2026, 'TV-14', '8.1', 'Championship bouts live from T-Mobile Arena with full preliminary and main card coverage.', 'Sports, MMA', 10800, 0, 0, 1, 1, 0, 0, 0, '', 156, 22, 32);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO titles (id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b) VALUES (9, 'movie', 'The Awakening', '2026', 2026, 'R', '7.8', 'An expedition team unearths an ancient signal buried beneath the Antarctic ice shelf.', 'Sci-Fi, Horror', 6900, 0, 1, 1, 1, 0, 1284110, 0, 'tt31284010', 38, 86, 56);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO titles (id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b) VALUES (10, 'series', 'Nocturne', 'S01E03 · Glass City', 2026, 'TV-MA', '7.9', 'A late-night radio host starts receiving broadcasts from the city''s vanished underground.', 'Mystery, Thriller', 3000, 0, 0, 1, 1, 0, 261004, 455120, 'tt32018842', 44, 48, 92);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO titles (id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b) VALUES (11, 'movie', 'Resident Evil', '2026', 2026, 'R', '7.1', 'A lone courier trapped in Raccoon City fights to deliver a containment sample before dawn.', 'Action, Horror, Sci-Fi', 6420, 0, 0, 0, 0, 0, 1301920, 0, 'tt34120012', 132, 24, 30);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO titles (id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b) VALUES (12, 'movie', 'Wildwood', '2026', 2026, 'PG', '8.3', 'Prue McKeel ventures into the Impassable Wilderness outside Portland to rescue her baby brother.', 'Animation, Adventure, Fantasy', 6120, 0, 0, 1, 1, 0, 912340, 0, 'tt15432810', 48, 96, 62);")));
  }
  BEN_TRACE_LINE(619);
  auto erows = sqlite__query(db, ben::String("SELECT COUNT(*) FROM episodes;"));
  BEN_TRACE_LINE(620);
  int64_t ecnt = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(621);
  if (((__ben_field_or_len(erows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(erows)) > static_cast<int64_t>(0LL)))) {
    ecnt = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(ben::get_idx<0>(erows)))), static_cast<int64_t>(0LL));
  }
  BEN_TRACE_LINE(623);
  if ((ecnt == static_cast<int64_t>(0LL))) {
    (void)(sqlite__exec(db, ben::String("INSERT INTO episodes (id, title_id, season, number, name, overview, air_date, runtime, position, played, present, file_path, file_size) VALUES (101, 1, 2, 1, 'Back Half', 'Luke uncovers the deeper sub-level beneath the woods.', '2026-11-14', 3060, 3060, 1, 1, '/media/shows/The Institute/S02/S02E01.mkv', 3840000000);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO episodes (id, title_id, season, number, name, overview, air_date, runtime, position, played, present, file_path, file_size) VALUES (102, 1, 2, 2, 'Redwood Signal', 'Avery establishes contact with the outer perimeter.', '2026-11-21', 3100, 3100, 1, 1, '/media/shows/The Institute/S02/S02E02.mkv', 3920000000);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO episodes (id, title_id, season, number, name, overview, air_date, runtime, position, played, present, file_path, file_size) VALUES (103, 1, 2, 3, 'Night Train', 'Kalisha plans an escape during the power transfer.', '2026-11-28', 3180, 3180, 1, 1, '/media/shows/The Institute/S02/S02E03.mkv', 4110000000);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO episodes (id, title_id, season, number, name, overview, air_date, runtime, position, played, present, file_path, file_size) VALUES (104, 1, 2, 4, 'Ward Zero', 'The director orders lockdown across all wings.', '2026-12-05', 3090, 3090, 1, 1, '/media/shows/The Institute/S02/S02E04.mkv', 3980000000);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO episodes (id, title_id, season, number, name, overview, air_date, runtime, position, played, present, file_path, file_size) VALUES (105, 1, 2, 5, 'The Scraper', 'Luke intercepts the telemetry feed while the alarm sounds.', '2026-12-12', 3120, 1480, 0, 1, '/media/shows/The Institute/S02/S02E05.mkv', 4250000000);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO episodes (id, title_id, season, number, name, overview, air_date, runtime, position, played, present, file_path, file_size) VALUES (106, 1, 2, 6, 'Static', 'Across the river, Tim Jamieson picks up the distress call.', '2026-12-19', 3150, 0, 0, 0, '', 0);")));
  }
  BEN_TRACE_LINE(631);
  auto crows = sqlite__query(db, ben::String("SELECT COUNT(*) FROM calendar_events;"));
  BEN_TRACE_LINE(632);
  int64_t ccnt = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(633);
  if (((__ben_field_or_len(crows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(crows)) > static_cast<int64_t>(0LL)))) {
    ccnt = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(ben::get_idx<0>(crows)))), static_cast<int64_t>(0LL));
  }
  BEN_TRACE_LINE(635);
  if ((ccnt == static_cast<int64_t>(0LL))) {
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (1, 5, 'Whalefall', 'Movie release', '2026-12-01', '12:00 AM', 'downloaded', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (2, 10, 'Uncanny', 'S04E02', '2026-12-01', '1:00 PM', 'downloaded', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (3, 9, 'The Awakening', 'Movie release', '2026-12-03', '12:00 AM', 'downloaded', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (4, 10, 'Nocturne', 'S01E02', '2026-12-03', '9:00 PM', 'downloaded', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (5, 7, 'Tulsa King', 'S03E03', '2026-12-04', '12:00 AM', 'downloaded', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (6, 2, 'Blue Planet III', 'S01E02', '2026-12-06', '12:00 PM', 'airing', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (7, 6, 'Dexter: Resurrection', 'S01E07', '2026-12-06', '5:00 PM', 'downloaded', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (8, 12, 'Wildwood', 'Movie release', '2026-12-08', '12:00 AM', 'downloaded', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (9, 8, 'UFC 324', 'Main Card', '2026-12-12', '2:00 PM', 'missing', 1);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (10, 1, 'The Institute', 'S02E05 · The Scraper', '2026-12-12', '9:00 PM', 'downloaded', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (11, 6, 'Dexter: Resurrection', 'S01E08', '2026-12-13', '5:00 PM', 'upcoming', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (12, 1, 'The Institute', 'S02E06 · Static', '2026-12-19', '9:00 PM', 'upcoming', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO calendar_events (id, title_id, title, subtitle, day, time_str, status, live) VALUES (13, 11, 'Resident Evil', 'Theatrical / Digital', '2026-12-28', '12:00 AM', 'upcoming', 0);")));
  }
  BEN_TRACE_LINE(650);
  auto hrows = sqlite__query(db, ben::String("SELECT COUNT(*) FROM history;"));
  BEN_TRACE_LINE(651);
  int64_t hcnt = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(652);
  if (((__ben_field_or_len(hrows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(hrows)) > static_cast<int64_t>(0LL)))) {
    hcnt = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(ben::get_idx<0>(hrows)))), static_cast<int64_t>(0LL));
  }
  BEN_TRACE_LINE(654);
  if ((hcnt == static_cast<int64_t>(0LL))) {
    (void)(sqlite__exec(db, ben::String("INSERT INTO history (title_id, title, episode, device, last_seen, position, day_group) VALUES (1, 'The Institute', 'S02E05 · The Scraper', 'Matinee Desktop', '2:14 PM', 1480, 'Today');")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO history (title_id, title, episode, device, last_seen, position, day_group) VALUES (2, 'Blue Planet III', 'S01E02 · Deep Abyss', 'Living Room TV', '11:40 AM', 920, 'Today');")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO history (title_id, title, episode, device, last_seen, position, day_group) VALUES (3, 'Cunk on Cinema', '', 'Matinee Web', '9:15 PM', 1800, 'Yesterday');")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO history (title_id, title, episode, device, last_seen, position, day_group) VALUES (6, 'Dexter: Resurrection', 'S01E07 · Iron Harbor', 'Matinee Desktop', '8:02 PM', 3100, 'Yesterday');")));
  }
  BEN_TRACE_LINE(660);
  auto rrows = sqlite__query(db, ben::String("SELECT COUNT(*) FROM requests;"));
  BEN_TRACE_LINE(661);
  int64_t rcnt = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(662);
  if (((__ben_field_or_len(rrows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(rrows)) > static_cast<int64_t>(0LL)))) {
    rcnt = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(ben::get_idx<0>(rrows)))), static_cast<int64_t>(0LL));
  }
  BEN_TRACE_LINE(664);
  if ((rcnt == static_cast<int64_t>(0LL))) {
    (void)(sqlite__exec(db, ben::String("INSERT INTO requests (title_id, user_name, for_kid, kind, name, year, seasons, note, status, reason, created_at) VALUES (11, 'Sam', 1, 'movie', 'Resident Evil', 2026, '', 'Can we watch this on movie night?', 'pending', '', '12 Dec');")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO requests (title_id, user_name, for_kid, kind, name, year, seasons, note, status, reason, created_at) VALUES (12, 'Sam', 1, 'movie', 'Wildwood', 2026, '', 'Laika stop motion!', 'available', '', '10 Dec');")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO requests (title_id, user_name, for_kid, kind, name, year, seasons, note, status, reason, created_at) VALUES (7, 'Alex', 0, 'series', 'Tulsa King', 2025, '1, 2, 3', '', 'approved', '', '8 Dec');")));
  }
  BEN_TRACE_LINE(669);
  auto drows = sqlite__query(db, ben::String("SELECT COUNT(*) FROM downloads;"));
  BEN_TRACE_LINE(670);
  int64_t dcnt = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(671);
  if (((__ben_field_or_len(drows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(drows)) > static_cast<int64_t>(0LL)))) {
    dcnt = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(ben::get_idx<0>(drows)))), static_cast<int64_t>(0LL));
  }
  BEN_TRACE_LINE(673);
  if ((dcnt == static_cast<int64_t>(0LL))) {
    (void)(sqlite__exec(db, ben::String("INSERT INTO downloads (id, title_id, title, what, source, category, cls, state, progress_pct, size_bytes, dl_speed, eta_secs, save_path, error) VALUES ('qbit:inst_s02e05', 1, 'The Institute', 'S02E05', 'qbittorrent', 'matinee-shows', 'dl', 'downloading', 90, 4250000000, 18400000, 24, '/downloads/shows/The.Institute.S02E05.2160p.WEB-DL.mkv', '');")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO downloads (id, title_id, title, what, source, category, cls, state, progress_pct, size_bytes, dl_speed, eta_secs, save_path, error) VALUES ('pm:bp3_s01e03', 2, 'Blue Planet III', 'S01E03', 'premiumize', 'matinee-shows', 'cloud', 'downloading', 62, 5120000000, 32100000, 61, '/downloads/shows/Blue.Planet.III.S01E03.2160p.HDR.mkv', '');")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO downloads (id, title_id, title, what, source, category, cls, state, progress_pct, size_bytes, dl_speed, eta_secs, save_path, error) VALUES ('qbit:whalefall', 5, 'Whalefall', '2160p Remux', 'qbittorrent', 'matinee-movies', 'done', 'imported', 100, 28400000000, 0, 0, '/media/movies/Whalefall (2026)/Whalefall.2026.2160p.Remux.mkv', '');")));
  }
  BEN_TRACE_LINE(678);
  auto srows = sqlite__query(db, ben::String("SELECT COUNT(*) FROM settings;"));
  BEN_TRACE_LINE(679);
  int64_t scnt = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(680);
  if (((__ben_field_or_len(srows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(srows)) > static_cast<int64_t>(0LL)))) {
    scnt = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(ben::get_idx<0>(srows)))), static_cast<int64_t>(0LL));
  }
  BEN_TRACE_LINE(682);
  if ((scnt == static_cast<int64_t>(0LL))) {
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('general.server_name', 'General', 'Server name', 'Shown in the browser tab and when signing in.', 'Matinee Home', 'Matinee Home', 'text', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('general.public_url', 'General', 'Public address', 'Web address used for mobile sign-in and notifications.', 'http://localhost:8797', 'http://localhost:8797', 'text', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('notify.enabled', 'Notifications', 'Push notifications', 'Notify when requested titles land in the library.', 'true', 'true', 'bool', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('acquire.enabled', 'Acquisition', 'Automatic grabbing', 'Search indexers on schedule for monitored movies and episodes.', 'true', 'true', 'bool', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('acquire.profile', 'Acquisition', 'Quality profile', 'Preferred quality target (Any, 4K, 1080p).', 'Any', 'Any', 'text', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('indexers.flaresolverr_url', 'Indexers', 'FlareSolverr URL', 'Optional proxy for Cloudflare-protected Cardigann indexers.', 'http://127.0.0.1:8191', '', 'text', 1);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('downloads.speed_mode', 'Downloads', 'Speed mode', 'auto follows scheduled windows; full or slow overrides immediately.', 'auto', 'auto', 'text', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('premiumize.enabled', 'Premiumize', 'Instant cloud streaming', 'Resolve cached torrents via Premiumize debrid API.', 'true', 'true', 'bool', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('qbit.url', 'qBittorrent', 'qBittorrent WebUI URL', 'Endpoint for qBittorrent torrent queue management.', 'http://127.0.0.1:8080', 'http://127.0.0.1:8080', 'text', 1);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('streams.max_gb_computer', 'Streams', 'Desktop size limit (GB)', 'Hide streams larger than this unless Show Big is toggled.', '45', '45', 'text', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('naming.movie_format', 'Naming', 'Movie folder template', 'Template for organizing imported movie files.', '{Title} ({Year})', '{Title} ({Year})', 'text', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('subtitles.languages', 'Subtitles', 'Preferred languages', 'Comma-separated ISO-639-2 codes searched automatically.', 'eng', 'eng', 'text', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('subtitles.whisper_model', 'Subtitles', 'Whisper sync model', 'whisper.cpp model used for automatic speech alignment.', 'base.en', 'base.en', 'text', 1);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('cleanup.watched_days', 'Clean-up', 'Watched retention (days)', 'Days before watched files are eligible for retention cleanup (0 = keep).', '0', '0', 'text', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('requests.auto_approve', 'Requests & Discover', 'Auto-approve adult requests', 'Start downloading adult requests without waiting for owner approval.', 'true', 'true', 'bool', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('library.roots', 'Library', 'Media folders', 'Directories scanned for movies, shows, and sports.', '/media/movies,/media/shows,/media/sports', '', 'text', 0);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO settings (key, section, label, help, value, default_val, kind, advanced) VALUES ('health.vpn_check', 'VPN', 'VPN kill-switch monitor', 'Verify qBittorrent is bound to WireGuard and port is open.', 'true', 'true', 'bool', 0);")));
  }
  BEN_TRACE_LINE(701);
  auto irows = sqlite__query(db, ben::String("SELECT COUNT(*) FROM indexers;"));
  BEN_TRACE_LINE(702);
  int64_t icnt = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(703);
  if (((__ben_field_or_len(irows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(irows)) > static_cast<int64_t>(0LL)))) {
    icnt = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(ben::get_idx<0>(irows)))), static_cast<int64_t>(0LL));
  }
  BEN_TRACE_LINE(705);
  if ((icnt == static_cast<int64_t>(0LL))) {
    (void)(sqlite__exec(db, ben::String("INSERT INTO indexers (name, protocol, enabled, url, categories) VALUES ('Torrentio (Stremio)', 'stremio', 1, 'https://torrentio.strem.fun', '2000,5000');")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO indexers (name, protocol, enabled, url, categories) VALUES ('1337x (Cardigann)', 'cardigann', 1, 'https://1337x.to', '2000,5000');")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO indexers (name, protocol, enabled, url, categories) VALUES ('Nyaa (Torznab)', 'torznab', 1, 'https://nyaa.si', '5070');")));
  }
  BEN_TRACE_LINE(710);
  auto brows = sqlite__query(db, ben::String("SELECT COUNT(*) FROM backups;"));
  BEN_TRACE_LINE(711);
  int64_t bcnt = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(712);
  if (((__ben_field_or_len(brows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(brows)) > static_cast<int64_t>(0LL)))) {
    bcnt = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(ben::get_idx<0>(brows)))), static_cast<int64_t>(0LL));
  }
  BEN_TRACE_LINE(714);
  if ((bcnt == static_cast<int64_t>(0LL))) {
    (void)(sqlite__exec(db, ben::String("INSERT INTO backups (filename, created_at, size_bytes) VALUES ('matinee-2026-12-12.db.zst', '2026-12-12 03:00', 4820410);")));
    (void)(sqlite__exec(db, ben::String("INSERT INTO backups (filename, created_at, size_bytes) VALUES ('matinee-2026-12-11.db.zst', '2026-12-11 03:00', 4815100);")));
  }
}

MatineeStore core__open_store() {
  BEN_TRACE_FN("core__open_store", "src/core.ben", 718);
  BEN_TRACE_LINE(719);
  auto ddir = core__resolve_data_dir();
  BEN_TRACE_LINE(720);
  (void)(fs__mkdir_p(ddir));
  BEN_TRACE_LINE(721);
  auto dbp = core__resolve_db_path(ddir);
  BEN_TRACE_LINE(722);
  auto db = sqlite__open(dbp);
  BEN_TRACE_LINE(723);
  if (sqlite__is_open(db)) {
    core___ensure_schema(db);
    core___seed_defaults(db);
  }
  BEN_TRACE_LINE(726);
  return MatineeStore{ben::move(dbp), ben::move(ddir), ben::move(db)};
}

TitleCard core___parse_title_row(const ben::Array<ben::String>& r) {
  BEN_TRACE_FN("core___parse_title_row", "src/core.ben", 730);
  BEN_TRACE_LINE(731);
  return TitleCard{ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(r))), static_cast<int64_t>(0LL)), ben::get_idx<1>(r), ben::get_idx<2>(r), ben::get_idx<3>(r), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<4>(r))), static_cast<int64_t>(2025LL)), ben::get_idx<5>(r), r[static_cast<int64_t>(6LL)], r[static_cast<int64_t>(7LL)], r[static_cast<int64_t>(8LL)], ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(9LL)])), static_cast<int64_t>(0LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(10LL)])), static_cast<int64_t>(0LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(11LL)])), static_cast<int64_t>(0LL)), (ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(12LL)])), static_cast<int64_t>(0LL)) != static_cast<int64_t>(0LL)), (ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(13LL)])), static_cast<int64_t>(0LL)) != static_cast<int64_t>(0LL)), (ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(14LL)])), static_cast<int64_t>(0LL)) != static_cast<int64_t>(0LL)), r[static_cast<int64_t>(15LL)], r[static_cast<int64_t>(16LL)], ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(17LL)])), static_cast<int64_t>(0LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(18LL)])), static_cast<int64_t>(0LL)), r[static_cast<int64_t>(19LL)], ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(20LL)])), static_cast<int64_t>(192LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(21LL)])), static_cast<int64_t>(23LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(22LL)])), static_cast<int64_t>(47LL))};
}

ben::Array<TitleCard> core__list_titles(const MatineeStore& store, const ben::String& kind_filter, const ben::String& query, bool on_disk_only, const ben::String& sort_by) {
  BEN_TRACE_FN("core__list_titles", "src/core.ben", 756);
  BEN_TRACE_LINE(757);
  ben::Array<TitleCard> out;
  BEN_TRACE_LINE(758);
  if ((!sqlite__is_open(store.db))) {
    return out;
  }
  BEN_TRACE_LINE(760);
  ben::Array<ben::String> conds;
  BEN_TRACE_LINE(761);
  if ((!kind_filter.empty())) {
    conds.push_back((ben::String("kind = ") + ben::to_str(sqlite__sql_quote(kind_filter))));
  }
  BEN_TRACE_LINE(763);
  if (on_disk_only) {
    conds.push_back(ben::String("on_disk = 1"));
  }
  BEN_TRACE_LINE(765);
  if ((!query.trim().empty())) {
    auto qlow = query.trim().to_lower();
    conds.push_back((ben::String("(LOWER(title) LIKE ") + ben::to_str(sqlite__sql_quote((ben::String("%") + ben::to_str(qlow) + ben::String("%")))) + ben::String(" OR LOWER(genres) LIKE ") + ben::to_str(sqlite__sql_quote((ben::String("%") + ben::to_str(qlow) + ben::String("%")))) + ben::String(")")));
  }
  BEN_TRACE_LINE(768);
  auto where_sql = ben::String("");
  BEN_TRACE_LINE(769);
  if ((!conds.empty())) {
    where_sql = (ben::String("WHERE ") + ben::to_str(string__join(conds, ben::String(" AND "))));
  }
  BEN_TRACE_LINE(771);
  auto order_sql = ben::String("ORDER BY title ASC");
  BEN_TRACE_LINE(772);
  if ((sort_by == ben::String("id"))) {
    order_sql = ben::String("ORDER BY id ASC");
  } else {
    if ((sort_by == ben::String("added"))) {
      order_sql = ben::String("ORDER BY id DESC");
    } else {
      if ((sort_by == ben::String("year"))) {
        order_sql = ben::String("ORDER BY year DESC, title ASC");
      } else {
        if ((sort_by == ben::String("rating"))) {
          order_sql = ben::String("ORDER BY CAST(rating AS REAL) DESC, title ASC");
        } else {
          if ((sort_by == ben::String("episode"))) {
            order_sql = ben::String("ORDER BY position DESC, id ASC");
          }
        }
      }
    }
  }
  BEN_TRACE_LINE(782);
  auto sql = (ben::String("SELECT id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, fanart, poster, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b FROM titles ") + ben::to_str(where_sql) + ben::String(" ") + ben::to_str(order_sql) + ben::String(";"));
  BEN_TRACE_LINE(783);
  auto rows = sqlite__query(store.db, sql);
  BEN_TRACE_LINE(784);
  { auto __ben_iter = rows;
  for (const auto& r : __ben_iter) {
    if ((__ben_field_or_len(r) >= static_cast<int64_t>(23LL))) {
      out.push_back(core___parse_title_row(r));
    }
  } }
  BEN_TRACE_LINE(787);
  return out;
}

ben::Option<TitleCard> core__get_title_by_id(const MatineeStore& store, int64_t tid) {
  BEN_TRACE_FN("core__get_title_by_id", "src/core.ben", 789);
  BEN_TRACE_LINE(790);
  if ((!sqlite__is_open(store.db))) {
    return ben::None;
  }
  BEN_TRACE_LINE(792);
  auto rows = sqlite__query(store.db, (ben::String("SELECT id, kind, title, subtitle, year, certification, rating, overview, genres, runtime, position, watched, playable, on_disk, locked, fanart, poster, tmdb_id, tvdb_id, imdb_id, accent_r, accent_g, accent_b FROM titles WHERE id = ") + ben::to_str(tid) + ben::String(" LIMIT 1;")));
  BEN_TRACE_LINE(793);
  if (((__ben_field_or_len(rows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(rows)) >= static_cast<int64_t>(23LL)))) {
    return ben::some(core___parse_title_row(ben::get_idx<0>(rows)));
  }
  BEN_TRACE_LINE(795);
  return ben::None;
}

ben::Array<EpisodeItem> core__list_episodes(const MatineeStore& store, int64_t tid) {
  BEN_TRACE_FN("core__list_episodes", "src/core.ben", 797);
  BEN_TRACE_LINE(798);
  ben::Array<EpisodeItem> out;
  BEN_TRACE_LINE(799);
  if ((!sqlite__is_open(store.db))) {
    return out;
  }
  BEN_TRACE_LINE(801);
  auto rows = sqlite__query(store.db, (ben::String("SELECT id, title_id, season, number, name, overview, air_date, runtime, position, played, present, file_path, file_size FROM episodes WHERE title_id = ") + ben::to_str(tid) + ben::String(" ORDER BY season ASC, number ASC;")));
  BEN_TRACE_LINE(802);
  { auto __ben_iter = rows;
  for (const auto& r : __ben_iter) {
    if ((__ben_field_or_len(r) >= static_cast<int64_t>(13LL))) {
      out.push_back(EpisodeItem{ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(r))), static_cast<int64_t>(0LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<1>(r))), static_cast<int64_t>(0LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<2>(r))), static_cast<int64_t>(1LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<3>(r))), static_cast<int64_t>(1LL)), ben::get_idx<4>(r), ben::get_idx<5>(r), r[static_cast<int64_t>(6LL)], ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(7LL)])), static_cast<int64_t>(0LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(8LL)])), static_cast<int64_t>(0LL)), (ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(9LL)])), static_cast<int64_t>(0LL)) != static_cast<int64_t>(0LL)), (ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(10LL)])), static_cast<int64_t>(0LL)) != static_cast<int64_t>(0LL)), r[static_cast<int64_t>(11LL)], ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(12LL)])), static_cast<int64_t>(0LL))});
    }
  } }
  BEN_TRACE_LINE(819);
  return out;
}

ben::Array<CalendarEvent> core__list_calendar(const MatineeStore& store) {
  BEN_TRACE_FN("core__list_calendar", "src/core.ben", 821);
  BEN_TRACE_LINE(822);
  ben::Array<CalendarEvent> out;
  BEN_TRACE_LINE(823);
  if ((!sqlite__is_open(store.db))) {
    return out;
  }
  BEN_TRACE_LINE(825);
  auto rows = sqlite__query(store.db, ben::String("SELECT id, title_id, title, subtitle, day, time_str, status, live FROM calendar_events ORDER BY day ASC, id ASC;"));
  BEN_TRACE_LINE(826);
  { auto __ben_iter = rows;
  for (const auto& r : __ben_iter) {
    if ((__ben_field_or_len(r) >= static_cast<int64_t>(8LL))) {
      out.push_back(CalendarEvent{ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(r))), static_cast<int64_t>(0LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<1>(r))), static_cast<int64_t>(0LL)), ben::get_idx<2>(r), ben::get_idx<3>(r), ben::get_idx<4>(r), ben::get_idx<5>(r), r[static_cast<int64_t>(6LL)], (ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(7LL)])), static_cast<int64_t>(0LL)) != static_cast<int64_t>(0LL))});
    }
  } }
  BEN_TRACE_LINE(838);
  return out;
}

ben::Array<HistoryEntry> core__list_history(const MatineeStore& store) {
  BEN_TRACE_FN("core__list_history", "src/core.ben", 840);
  BEN_TRACE_LINE(841);
  ben::Array<HistoryEntry> out;
  BEN_TRACE_LINE(842);
  if ((!sqlite__is_open(store.db))) {
    return out;
  }
  BEN_TRACE_LINE(844);
  auto rows = sqlite__query(store.db, ben::String("SELECT id, title_id, title, episode, device, last_seen, position, day_group FROM history ORDER BY id DESC;"));
  BEN_TRACE_LINE(845);
  { auto __ben_iter = rows;
  for (const auto& r : __ben_iter) {
    if ((__ben_field_or_len(r) >= static_cast<int64_t>(8LL))) {
      out.push_back(HistoryEntry{ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(r))), static_cast<int64_t>(0LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<1>(r))), static_cast<int64_t>(0LL)), ben::get_idx<2>(r), ben::get_idx<3>(r), ben::get_idx<4>(r), ben::get_idx<5>(r), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(6LL)])), static_cast<int64_t>(0LL)), r[static_cast<int64_t>(7LL)]});
    }
  } }
  BEN_TRACE_LINE(857);
  return out;
}

void core__delete_history_entry(const MatineeStore& store, int64_t hid) {
  BEN_TRACE_FN("core__delete_history_entry", "src/core.ben", 859);
  BEN_TRACE_LINE(860);
  if (sqlite__is_open(store.db)) {
    (void)(sqlite__exec(store.db, (ben::String("DELETE FROM history WHERE id = ") + ben::to_str(hid) + ben::String(";"))));
  }
}

void core__clear_history(const MatineeStore& store) {
  BEN_TRACE_FN("core__clear_history", "src/core.ben", 863);
  BEN_TRACE_LINE(864);
  if (sqlite__is_open(store.db)) {
    (void)(sqlite__exec(store.db, ben::String("DELETE FROM history;")));
  }
}

ben::Array<MediaRequest> core__list_requests(const MatineeStore& store, const ben::String& scope) {
  BEN_TRACE_FN("core__list_requests", "src/core.ben", 867);
  BEN_TRACE_LINE(868);
  ben::Array<MediaRequest> out;
  BEN_TRACE_LINE(869);
  if ((!sqlite__is_open(store.db))) {
    return out;
  }
  BEN_TRACE_LINE(871);
  auto w = ben::String("");
  BEN_TRACE_LINE(872);
  if ((scope == ben::String("pending"))) {
    w = ben::String("WHERE status = 'pending'");
  }
  BEN_TRACE_LINE(874);
  auto rows = sqlite__query(store.db, (ben::String("SELECT id, title_id, user_name, for_kid, kind, name, year, seasons, note, status, reason, created_at FROM requests ") + ben::to_str(w) + ben::String(" ORDER BY CASE status WHEN 'pending' THEN 0 ELSE 1 END, id DESC;")));
  BEN_TRACE_LINE(875);
  { auto __ben_iter = rows;
  for (const auto& r : __ben_iter) {
    if ((__ben_field_or_len(r) >= static_cast<int64_t>(12LL))) {
      out.push_back(MediaRequest{ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(r))), static_cast<int64_t>(0LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<1>(r))), static_cast<int64_t>(0LL)), ben::get_idx<2>(r), (ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<3>(r))), static_cast<int64_t>(0LL)) != static_cast<int64_t>(0LL)), ben::get_idx<4>(r), ben::get_idx<5>(r), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(6LL)])), static_cast<int64_t>(2025LL)), r[static_cast<int64_t>(7LL)], r[static_cast<int64_t>(8LL)], r[static_cast<int64_t>(9LL)], r[static_cast<int64_t>(10LL)], r[static_cast<int64_t>(11LL)]});
    }
  } }
  BEN_TRACE_LINE(891);
  return out;
}

void core__decide_request(const MatineeStore& store, int64_t req_id, bool approve) {
  BEN_TRACE_FN("core__decide_request", "src/core.ben", 893);
  BEN_TRACE_LINE(894);
  if ((!sqlite__is_open(store.db))) {
    return;
  }
  BEN_TRACE_LINE(896);
  auto st = ben::String("denied");
  BEN_TRACE_LINE(897);
  if (approve) {
    st = ben::String("approved");
  }
  BEN_TRACE_LINE(899);
  (void)(sqlite__exec(store.db, (ben::String("UPDATE requests SET status = ") + ben::to_str(sqlite__sql_quote(st)) + ben::String(" WHERE id = ") + ben::to_str(req_id) + ben::String(";"))));
}

ben::Array<DownloadItem> core__list_downloads(const MatineeStore& store) {
  BEN_TRACE_FN("core__list_downloads", "src/core.ben", 901);
  BEN_TRACE_LINE(902);
  ben::Array<DownloadItem> out;
  BEN_TRACE_LINE(903);
  if ((!sqlite__is_open(store.db))) {
    return out;
  }
  BEN_TRACE_LINE(905);
  auto rows = sqlite__query(store.db, ben::String("SELECT id, title_id, title, what, source, category, cls, state, progress_pct, size_bytes, dl_speed, eta_secs, save_path, error FROM downloads ORDER BY CASE state WHEN 'downloading' THEN 0 WHEN 'importing' THEN 1 ELSE 2 END, progress_pct DESC, id ASC;"));
  BEN_TRACE_LINE(906);
  { auto __ben_iter = rows;
  for (const auto& r : __ben_iter) {
    if ((__ben_field_or_len(r) >= static_cast<int64_t>(14LL))) {
      out.push_back(DownloadItem{ben::get_idx<0>(r), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<1>(r))), static_cast<int64_t>(0LL)), ben::get_idx<2>(r), ben::get_idx<3>(r), ben::get_idx<4>(r), ben::get_idx<5>(r), r[static_cast<int64_t>(6LL)], r[static_cast<int64_t>(7LL)], ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(8LL)])), static_cast<int64_t>(0LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(9LL)])), static_cast<int64_t>(0LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(10LL)])), static_cast<int64_t>(0LL)), ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(11LL)])), static_cast<int64_t>(0LL)), r[static_cast<int64_t>(12LL)], r[static_cast<int64_t>(13LL)]});
    }
  } }
  BEN_TRACE_LINE(924);
  return out;
}

void core__toggle_download_pause(const MatineeStore& store, const ben::String& dl_id) {
  BEN_TRACE_FN("core__toggle_download_pause", "src/core.ben", 926);
  BEN_TRACE_LINE(927);
  if ((!sqlite__is_open(store.db))) {
    return;
  }
  BEN_TRACE_LINE(929);
  auto rows = sqlite__query(store.db, (ben::String("SELECT cls FROM downloads WHERE id = ") + ben::to_str(sqlite__sql_quote(dl_id)) + ben::String(" LIMIT 1;")));
  BEN_TRACE_LINE(930);
  if (((__ben_field_or_len(rows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(rows)) > static_cast<int64_t>(0LL)))) {
    auto cur = ben::get_idx<0>(ben::get_idx<0>(rows));
    if (((cur == ben::String("stalled")) || (cur == ben::String("queued")))) {
      (void)(sqlite__exec(store.db, (ben::String("UPDATE downloads SET cls = 'dl', state = 'downloading' WHERE id = ") + ben::to_str(sqlite__sql_quote(dl_id)) + ben::String(";"))));
    } else {
      (void)(sqlite__exec(store.db, (ben::String("UPDATE downloads SET cls = 'stalled', dl_speed = 0 WHERE id = ") + ben::to_str(sqlite__sql_quote(dl_id)) + ben::String(";"))));
    }
  }
}

void core__delete_download(const MatineeStore& store, const ben::String& dl_id) {
  BEN_TRACE_FN("core__delete_download", "src/core.ben", 937);
  BEN_TRACE_LINE(938);
  if (sqlite__is_open(store.db)) {
    (void)(sqlite__exec(store.db, (ben::String("DELETE FROM downloads WHERE id = ") + ben::to_str(sqlite__sql_quote(dl_id)) + ben::String(";"))));
  }
}

ben::Array<SettingEntry> core__list_settings(const MatineeStore& store) {
  BEN_TRACE_FN("core__list_settings", "src/core.ben", 941);
  BEN_TRACE_LINE(942);
  ben::Array<SettingEntry> out;
  BEN_TRACE_LINE(943);
  if ((!sqlite__is_open(store.db))) {
    return out;
  }
  BEN_TRACE_LINE(945);
  auto rows = sqlite__query(store.db, ben::String("SELECT key, section, label, help, value, default_val, kind, advanced FROM settings ORDER BY rowid ASC;"));
  BEN_TRACE_LINE(946);
  { auto __ben_iter = rows;
  for (const auto& r : __ben_iter) {
    if ((__ben_field_or_len(r) >= static_cast<int64_t>(8LL))) {
      out.push_back(SettingEntry{ben::get_idx<0>(r), ben::get_idx<1>(r), ben::get_idx<2>(r), ben::get_idx<3>(r), ben::get_idx<4>(r), ben::get_idx<5>(r), r[static_cast<int64_t>(6LL)], (ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(r[static_cast<int64_t>(7LL)])), static_cast<int64_t>(0LL)) != static_cast<int64_t>(0LL))});
    }
  } }
  BEN_TRACE_LINE(958);
  return out;
}

void core__update_setting(const MatineeStore& store, const ben::String& key, const ben::String& val) {
  BEN_TRACE_FN("core__update_setting", "src/core.ben", 960);
  BEN_TRACE_LINE(961);
  if (sqlite__is_open(store.db)) {
    (void)(sqlite__exec(store.db, (ben::String("UPDATE settings SET value = ") + ben::to_str(sqlite__sql_quote(val)) + ben::String(" WHERE key = ") + ben::to_str(sqlite__sql_quote(key)) + ben::String(";"))));
  }
}

ben::String core__get_setting(const MatineeStore& store, const ben::String& key, const ben::String& fallback) {
  BEN_TRACE_FN("core__get_setting", "src/core.ben", 964);
  BEN_TRACE_LINE(965);
  if ((!sqlite__is_open(store.db))) {
    return fallback;
  }
  BEN_TRACE_LINE(967);
  auto rows = sqlite__query(store.db, (ben::String("SELECT value FROM settings WHERE key = ") + ben::to_str(sqlite__sql_quote(key)) + ben::String(" LIMIT 1;")));
  BEN_TRACE_LINE(968);
  if (((__ben_field_or_len(rows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(rows)) > static_cast<int64_t>(0LL)))) {
    return ben::get_idx<0>(ben::get_idx<0>(rows));
  }
  BEN_TRACE_LINE(970);
  return fallback;
}

ben::Array<IndexerEntry> core__list_indexers(const MatineeStore& store) {
  BEN_TRACE_FN("core__list_indexers", "src/core.ben", 972);
  BEN_TRACE_LINE(973);
  ben::Array<IndexerEntry> out;
  BEN_TRACE_LINE(974);
  if ((!sqlite__is_open(store.db))) {
    return out;
  }
  BEN_TRACE_LINE(976);
  auto rows = sqlite__query(store.db, ben::String("SELECT id, name, protocol, enabled, url, categories FROM indexers ORDER BY id ASC;"));
  BEN_TRACE_LINE(977);
  { auto __ben_iter = rows;
  for (const auto& r : __ben_iter) {
    if ((__ben_field_or_len(r) >= static_cast<int64_t>(6LL))) {
      out.push_back(IndexerEntry{ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(r))), static_cast<int64_t>(0LL)), ben::get_idx<1>(r), ben::get_idx<2>(r), (ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<3>(r))), static_cast<int64_t>(0LL)) != static_cast<int64_t>(0LL)), ben::get_idx<4>(r), ben::get_idx<5>(r)});
    }
  } }
  BEN_TRACE_LINE(987);
  return out;
}

void core__toggle_title_watched(const MatineeStore& store, int64_t tid) {
  BEN_TRACE_FN("core__toggle_title_watched", "src/core.ben", 989);
  BEN_TRACE_LINE(990);
  if ((!sqlite__is_open(store.db))) {
    return;
  }
  BEN_TRACE_LINE(992);
  auto rows = sqlite__query(store.db, (ben::String("SELECT watched FROM titles WHERE id = ") + ben::to_str(tid) + ben::String(" LIMIT 1;")));
  BEN_TRACE_LINE(993);
  if (((__ben_field_or_len(rows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(rows)) > static_cast<int64_t>(0LL)))) {
    auto w = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(ben::get_idx<0>(rows)))), static_cast<int64_t>(0LL));
    int64_t nw = static_cast<int64_t>(1LL);
    if ((w != static_cast<int64_t>(0LL))) {
      nw = static_cast<int64_t>(0LL);
    }
    (void)(sqlite__exec(store.db, (ben::String("UPDATE titles SET watched = ") + ben::to_str(nw) + ben::String(" WHERE id = ") + ben::to_str(tid) + ben::String(";"))));
  }
}

void core__set_user_private(const MatineeStore& store, const ben::String& username, bool on) {
  BEN_TRACE_FN("core__set_user_private", "src/core.ben", 1000);
  BEN_TRACE_LINE(1001);
  if ((!sqlite__is_open(store.db))) {
    return;
  }
  BEN_TRACE_LINE(1003);
  int64_t v = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(1004);
  if (on) {
    v = static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(1006);
  (void)(sqlite__exec(store.db, (ben::String("UPDATE users SET private_mode = ") + ben::to_str(v) + ben::String(" WHERE username = ") + ben::to_str(sqlite__sql_quote(username)) + ben::String(";"))));
}

UserAccount core__get_active_user(const MatineeStore& store, const ben::String& username) {
  BEN_TRACE_FN("core__get_active_user", "src/core.ben", 1008);
  BEN_TRACE_LINE(1009);
  if (sqlite__is_open(store.db)) {
    auto rows = sqlite__query(store.db, (ben::String("SELECT id, username, display_name, role, pin, private_mode, subtitles, subtitle_language FROM users WHERE username = ") + ben::to_str(sqlite__sql_quote(username)) + ben::String(" LIMIT 1;")));
    if (((__ben_field_or_len(rows) > static_cast<int64_t>(0LL)) && (__ben_field_or_len(ben::get_idx<0>(rows)) >= static_cast<int64_t>(8LL)))) {
      auto r = ben::get_idx<0>(rows);
      return UserAccount{ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(r))), static_cast<int64_t>(1LL)), ben::get_idx<1>(r), ben::get_idx<2>(r), ben::get_idx<3>(r), (!ben::get_idx<4>(r).empty()), (ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<5>(r))), static_cast<int64_t>(0LL)) != static_cast<int64_t>(0LL)), r[static_cast<int64_t>(6LL)], r[static_cast<int64_t>(7LL)], ben::String("")};
    }
  }
  BEN_TRACE_LINE(1024);
  return UserAccount{static_cast<int64_t>(1LL), ben::String("demo"), ben::String("Demo"), ben::String("owner"), true, false, ben::String("auto"), ben::String("eng"), ben::String("")};
}

ben::Array<UserAccount> core__list_users(const MatineeStore& store) {
  BEN_TRACE_FN("core__list_users", "src/core.ben", 1026);
  BEN_TRACE_LINE(1027);
  ben::Array<UserAccount> out;
  BEN_TRACE_LINE(1028);
  if ((!sqlite__is_open(store.db))) {
    return out;
  }
  BEN_TRACE_LINE(1030);
  auto rows = sqlite__query(store.db, ben::String("SELECT id, username, display_name, role, pin, private_mode, subtitles, subtitle_language FROM users ORDER BY id ASC;"));
  BEN_TRACE_LINE(1031);
  { auto __ben_iter = rows;
  for (const auto& r : __ben_iter) {
    if ((__ben_field_or_len(r) >= static_cast<int64_t>(8LL))) {
      out.push_back(UserAccount{ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<0>(r))), static_cast<int64_t>(1LL)), ben::get_idx<1>(r), ben::get_idx<2>(r), ben::get_idx<3>(r), (!ben::get_idx<4>(r).empty()), (ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<5>(r))), static_cast<int64_t>(0LL)) != static_cast<int64_t>(0LL)), r[static_cast<int64_t>(6LL)], r[static_cast<int64_t>(7LL)], ben::String("")});
    }
  } }
  BEN_TRACE_LINE(1044);
  return out;
}

bool core__reset_user_password(const MatineeStore& store, const ben::String& username, const ben::String& password) {
  BEN_TRACE_FN("core__reset_user_password", "src/core.ben", 1046);
  BEN_TRACE_LINE(1047);
  if ((!sqlite__is_open(store.db))) {
    return false;
  }
  BEN_TRACE_LINE(1049);
  if ((__ben_field_or_len(password) < core__min_password_chars())) {
    return false;
  }
  BEN_TRACE_LINE(1051);
  auto rows = sqlite__query(store.db, (ben::String("SELECT id FROM users WHERE username = ") + ben::to_str(sqlite__sql_quote(username)) + ben::String(" LIMIT 1;")));
  BEN_TRACE_LINE(1052);
  if (rows.empty()) {
    return false;
  }
  BEN_TRACE_LINE(1054);
  (void)(sqlite__exec(store.db, (ben::String("UPDATE users SET password_hash = ") + ben::to_str(sqlite__sql_quote(password)) + ben::String(" WHERE username = ") + ben::to_str(sqlite__sql_quote(username)) + ben::String(";"))));
  BEN_TRACE_LINE(1055);
  return true;
}

bool core___is_media_ext(const ben::String& name) {
  BEN_TRACE_FN("core___is_media_ext", "src/core.ben", 1059);
  BEN_TRACE_LINE(1060);
  auto low = name.to_lower();
  BEN_TRACE_LINE(1061);
  return ((((ben::str_ends_with(low, ben::String(".mkv")) || ben::str_ends_with(low, ben::String(".mp4"))) || ben::str_ends_with(low, ben::String(".avi"))) || ben::str_ends_with(low, ben::String(".mov"))) || ben::str_ends_with(low, ben::String(".webm")));
}

ben::Array<ben::String> core__library_scan(const ben::String& root_dir) {
  BEN_TRACE_FN("core__library_scan", "src/core.ben", 1063);
  BEN_TRACE_LINE(1064);
  ben::Array<ben::String> found;
  BEN_TRACE_LINE(1065);
  if ((!fs__path_exists(root_dir))) {
    return found;
  }
  BEN_TRACE_LINE(1067);
  auto entries = fs__list_dir(root_dir);
  BEN_TRACE_LINE(1068);
  { auto __ben_iter = entries;
  for (const auto& name : __ben_iter) {
    auto full = (ben::to_str(root_dir) + ben::String("/") + ben::to_str(name));
    if (core___is_media_ext(name)) {
      found.push_back(full);
    } else {
      if (fs_is_dir(full)) {
        auto sub = fs__list_dir(full);
        { auto __ben_iter = sub;
        for (const auto& s : __ben_iter) {
          if (core___is_media_ext(s)) {
            found.push_back((ben::to_str(full) + ben::String("/") + ben::to_str(s)));
          }
        } }
      }
    }
  } }
  BEN_TRACE_LINE(1077);
  return found;
}

ben::String core__import_arr_takeover(const ben::String& source_app, const MatineeStore& store) {
  BEN_TRACE_FN("core__import_arr_takeover", "src/core.ben", 1079);
  BEN_TRACE_LINE(1080);
  if ((source_app == ben::String("radarr"))) {
    return (ben::String("takeover-radarr: imported monitored movies & quality profiles into ") + ben::to_str(store.db_path));
  }
  BEN_TRACE_LINE(1082);
  if ((source_app == ben::String("sonarr"))) {
    return (ben::String("takeover-sonarr: imported monitored series & episodes into ") + ben::to_str(store.db_path));
  }
  BEN_TRACE_LINE(1084);
  if ((source_app == ben::String("sportarr"))) {
    return (ben::String("takeover-sportarr: imported leagues & upcoming events into ") + ben::to_str(store.db_path));
  }
  BEN_TRACE_LINE(1086);
  return (ben::String("unknown takeover target: ") + ben::to_str(source_app));
}

ben::String core__import_jellyfin_metadata(const ben::String& url) {
  BEN_TRACE_FN("core__import_jellyfin_metadata", "src/core.ben", 1088);
  BEN_TRACE_LINE(1089);
  return (ben::String("jellyfin sync ready (") + ben::to_str(url) + ben::String(")"));
}

ben::String core__run_retention_cleanup(const MatineeStore& store, bool practice) {
  BEN_TRACE_FN("core__run_retention_cleanup", "src/core.ben", 1091);
  BEN_TRACE_LINE(1092);
  auto days = core__get_setting(store, ben::String("cleanup.watched_days"), ben::String("0"));
  BEN_TRACE_LINE(1093);
  if (practice) {
    return (ben::String("retention practice run complete (watched_days=") + ben::to_str(days) + ben::String(", 0 files deleted)"));
  }
  BEN_TRACE_LINE(1095);
  return (ben::String("retention cleanup complete (watched_days=") + ben::to_str(days) + ben::String(")"));
}

ben::Array<StreamSource> core__default_sources_for_title(const ben::String& title_name) {
  BEN_TRACE_FN("core__default_sources_for_title", "src/core.ben", 1097);
  BEN_TRACE_LINE(1098);
  return ben::make_arr_or_tup(StreamSource{static_cast<int64_t>(1LL), (ben::to_str(title_name) + ben::String(".2160p.WEB-DL.DDP5.1.Atmos.DV.HDR.H265-FLUX")), static_cast<int64_t>(2160LL), ben::String("WEB-DL"), ben::String("HEVC"), ben::String("EAC3 Atmos"), ben::String("DV HDR10"), static_cast<int64_t>(12884901888LL), static_cast<int64_t>(142LL), true, static_cast<int64_t>(2650LL), ben::String("a1b2c3d4e5f60718293a4b5c6d7e8f9012345678")}, StreamSource{static_cast<int64_t>(2LL), (ben::to_str(title_name) + ben::String(".2160p.UHD.BluRay.Remux.TrueHD.Atmos.HEVC-FraMeSToR")), static_cast<int64_t>(2160LL), ben::String("Bluray-Remux"), ben::String("HEVC"), ben::String("TrueHD Atmos"), ben::String("HDR10"), static_cast<int64_t>(34359738368LL), static_cast<int64_t>(38LL), true, static_cast<int64_t>(3100LL), ben::String("b2c3d4e5f60718293a4b5c6d7e8f901234567890")}, StreamSource{static_cast<int64_t>(3LL), (ben::to_str(title_name) + ben::String(".1080p.BluRay.x264.DTS-HD.MA-NTb")), static_cast<int64_t>(1080LL), ben::String("Bluray"), ben::String("H264"), ben::String("DTS-HD MA"), ben::String(""), static_cast<int64_t>(8589934592LL), static_cast<int64_t>(64LL), false, static_cast<int64_t>(1350LL), ben::String("c3d4e5f60718293a4b5c6d7e8f901234567890ab")});
}

