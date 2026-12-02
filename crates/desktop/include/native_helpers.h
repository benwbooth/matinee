// Qt-side helpers Matinee's Rust code calls: the application (native
// text), the QML engine (theme icons, signed-in artwork with a disk cache),
// idle inhibit while playing, and the screenshot hook.
#pragma once

#include <QtCore/QString>

void matinee_create_app();
int matinee_run(const QString& url, const QString& importPath);
void matinee_set_icon_theme(bool dark);
void matinee_grab_windows(const QString& path);
// Requests to `server` (scheme://host:port) carry `cookie` ("name=value").
void matinee_set_auth(const QString& server, const QString& cookie);
// Keep the screen awake (org.freedesktop.ScreenSaver Inhibit) or not.
void matinee_inhibit_idle(bool on);
