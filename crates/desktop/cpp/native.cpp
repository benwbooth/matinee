#include "native_helpers.h"
#include "global_menu.h"
#include "mpv_gl.h"
#include <QtCore/QProcessEnvironment>

#include <QtCore/QDir>
#include <QtCore/QLockFile>
#include <QtCore/QThread>
#include <QtCore/QFile>
#include <QtCore/QUrl>
#include <QtCore/QUrlQuery>
#include <QtCore/QMutex>
#include <QtCore/QStandardPaths>
#ifdef Q_OS_LINUX
#include <QtDBus/QDBusConnection>
#include <QtDBus/QDBusMessage>
#include <QtDBus/QDBusPendingCallWatcher>
#include <QtDBus/QDBusPendingReply>
#endif
#include <QtNetwork/QLocalServer>
#include <QtNetwork/QLocalSocket>
#include <QtNetwork/QNetworkAccessManager>
#include <QtNetwork/QNetworkDiskCache>
#include <QtNetwork/QNetworkRequest>
#include <QtQml/QQmlNetworkAccessManagerFactory>
#include <QtGui/QFontDatabase>
#include <QtGui/QGuiApplication>
#include <QtGui/QIcon>
#include <QtGui/QPainter>
#include <QtGui/QSurfaceFormat>
#include <QtGui/QWindow>
#include <QtQml/QQmlApplicationEngine>
#include <QtQml/qqml.h>
#include <QtQuick/QQuickImageProvider>
#include <QtQuick/QQuickWindow>
#include <algorithm>

// Puts back what start-up changed in the environment for Qt (noted as
// __APP_ORIG_<name>: empty = unset, else "=value"), once the main QML has
// loaded, so programs this app starts get the desktop's own (our
// QT_QUICK_CONTROLS_STYLE=Basic made KDE apps opened from here draw plain
// light controls, 2026-11-25).
static void restoreLaunchEnv()
{
    const QStringList keys = QProcessEnvironment::systemEnvironment().keys();
    for (const QString& k : keys) {
        if (!k.startsWith(QLatin1String("__APP_ORIG_")))
            continue;
        const QByteArray key = k.toLocal8Bit();
        const QByteArray name = k.mid(11).toLocal8Bit();
        const QByteArray v = qgetenv(key.constData());
        if (v.startsWith('='))
            qputenv(name.constData(), v.mid(1));
        else
            qunsetenv(name.constData());
        qunsetenv(key.constData());
    }
}

namespace {

// image://icon/<name>[|fallback...]?tint=rrggbb : a freedesktop theme icon,
// drawn at exactly the size asked (line-art glyphs lose strokes when
// shrunk), optionally recoloured (one-colour toolbar glyphs).
class IconProvider : public QQuickImageProvider {
public:
    // QImage, not QPixmap: this runs on a loader thread.
    IconProvider() : QQuickImageProvider(QQuickImageProvider::Image, QQuickImageProvider::ForceAsynchronousImageLoading) {}
    QImage requestImage(const QString& id, QSize* size, const QSize& req) override
    {
        const int s = qMax(16, qMax(req.width(), req.height()));
        QString key = id;
        QColor tint;
        const int q = key.lastIndexOf(QLatin1Char('?'));
        if (q >= 0) {
            const QUrlQuery query(key.mid(q + 1));
            if (query.hasQueryItem(QStringLiteral("tint")))
                tint = QColor(QLatin1Char('#') + query.queryItemValue(QStringLiteral("tint")));
            key.truncate(q);
        }
        QIcon icon;
        for (const QString& n : QUrl::fromPercentEncoding(key.toUtf8()).split(QLatin1Char('|'), Qt::SkipEmptyParts)) {
            if (QIcon::hasThemeIcon(n)) { icon = QIcon::fromTheme(n); break; }
        }
        QImage img(s, s, QImage::Format_ARGB32_Premultiplied);
        img.fill(Qt::transparent);
        if (!icon.isNull()) {
            QPainter p(&img);
            icon.paint(&p, QRect(0, 0, s, s));
            if (tint.isValid() && tint.alpha() > 0) {
                p.setCompositionMode(QPainter::CompositionMode_SourceIn);
                p.fillRect(img.rect(), tint);
            }
        }
        if (size) *size = img.size();
        return img;
    }
};

// Artwork comes from the server's /api/img, which needs the session: every
// request QML makes to the server carries the cookie. Posters are kept in
// a disk cache, so browsing is quick and works for what was seen offline.
QMutex g_authLock;
QString g_server;
QByteArray g_cookie;

class SignedInNam : public QNetworkAccessManager {
public:
    using QNetworkAccessManager::QNetworkAccessManager;
protected:
    QNetworkReply* createRequest(Operation op, const QNetworkRequest& original, QIODevice* data) override
    {
        QNetworkRequest req(original);
        {
            QMutexLocker l(&g_authLock);
            const QUrl u = req.url();
            const QString origin = u.scheme() + QStringLiteral("://") + u.authority();
            if (!g_cookie.isEmpty() && !g_server.isEmpty() && origin == g_server)
                req.setRawHeader("Cookie", g_cookie);
        }
        req.setAttribute(QNetworkRequest::CacheLoadControlAttribute, QNetworkRequest::PreferCache);
        return QNetworkAccessManager::createRequest(op, req, data);
    }
};

class SignedInNamFactory : public QQmlNetworkAccessManagerFactory {
public:
    QNetworkAccessManager* create(QObject* parent) override
    {
        auto* nam = new SignedInNam(parent);
        auto* cache = new QNetworkDiskCache(nam);
        QString dir = QString::fromLocal8Bit(qgetenv("XDG_CACHE_HOME"));
        if (dir.isEmpty()) dir = QDir::homePath() + QStringLiteral("/.cache");
        cache->setCacheDirectory(dir + QStringLiteral("/matinee-desktop/artwork"));
        cache->setMaximumCacheSize(qint64(400) * 1024 * 1024);
        nam->setCache(cache);
        return nam;
    }
};

bool themeExists(const QString& name)
{
    for (const QString& d : QIcon::themeSearchPaths())
        if (QFile::exists(d + QLatin1Char('/') + name + QStringLiteral("/index.theme"))) return true;
    return false;
}

}  // namespace

void matinee_create_app()
{
#ifdef Q_OS_MACOS
    // macOS defaults to OpenGL 2.1 Compatibility unless Core 4.1 is requested;
    // mpv's VideoToolbox hwdec and modern GLSL scalers require >= OpenGL 3.0.
    QSurfaceFormat fmt = QSurfaceFormat::defaultFormat();
    fmt.setVersion(4, 1);
    fmt.setProfile(QSurfaceFormat::CoreProfile);
    QSurfaceFormat::setDefaultFormat(fmt);
#endif
    // Native (FreeType) text everywhere: Qt Quick's distance-field text is
    // soft at fractional scales. Must be set before any window exists.
    QQuickWindow::setTextRenderType(QQuickWindow::NativeTextRendering);
    static int argc = 1;
    static char name[] = "matinee-desktop";
    static char* argv[] = { name, nullptr };
    new QGuiApplication(argc, argv);
    QGuiApplication::setApplicationName(QStringLiteral("matinee-desktop"));
    QGuiApplication::setApplicationDisplayName(QStringLiteral("Matinee"));
    QGuiApplication::setApplicationVersion(QStringLiteral(MATINEE_VERSION));
    QGuiApplication::setOrganizationName(QStringLiteral("matinee"));
    QGuiApplication::setDesktopFileName(QStringLiteral("matinee"));
    QGuiApplication::setWindowIcon(QIcon::fromTheme(QStringLiteral("matinee"), QIcon::fromTheme(QStringLiteral("video-x-generic"))));
    // Inter (SF Pro's open relative) when SF Pro isn't installed: the
    // package hands its folder over in MATINEE_FONT_DIR, as grove does.
    const QString fontDir = QString::fromLocal8Bit(qgetenv("MATINEE_FONT_DIR"));
    if (!fontDir.isEmpty()) {
        const QFileInfoList files = QDir(fontDir).entryInfoList({ QStringLiteral("Inter*.tt*") }, QDir::Files);
        for (const QFileInfo& f : files) QFontDatabase::addApplicationFont(f.absoluteFilePath());
    }
    // Icon theme folders from the XDG directories (some platform plugins,
    // e.g. offscreen, leave only Qt's resources).
    QStringList paths = QIcon::themeSearchPaths();
    const QString home = QDir::homePath();
    QString dataHome = QString::fromLocal8Bit(qgetenv("XDG_DATA_HOME"));
    if (dataHome.isEmpty()) dataHome = home + QStringLiteral("/.local/share");
    QStringList want {
        QCoreApplication::applicationDirPath() + QStringLiteral("/../Resources/icons"),
        QCoreApplication::applicationDirPath() + QStringLiteral("/icons"),
        dataHome + QStringLiteral("/icons"),
        home + QStringLiteral("/.icons")
    };
    QString dirs = QString::fromLocal8Bit(qgetenv("XDG_DATA_DIRS"));
    if (dirs.isEmpty()) dirs = QStringLiteral("/usr/local/share:/usr/share");
    for (const QString& d : dirs.split(QLatin1Char(':'), Qt::SkipEmptyParts)) want << d + QStringLiteral("/icons");
    want << QStringLiteral("/run/current-system/sw/share/icons") << home + QStringLiteral("/.nix-profile/share/icons");
    for (const QString& w : want)
        if (!paths.contains(w) && QFile::exists(w)) paths << w;
    QIcon::setThemeSearchPaths(paths);
    matinee_set_icon_theme(true);
}

void matinee_set_icon_theme(bool dark)
{
    // The desktop's own theme when it set one; else WhiteSur (as grove),
    // then Breeze's or Adwaita's icon data.
    static const QString desktop = QIcon::themeName();
    if (!desktop.isEmpty() && desktop != QLatin1String("hicolor")) return;
    const QStringList tries = dark ? QStringList { QStringLiteral("WhiteSur-dark"), QStringLiteral("breeze-dark"), QStringLiteral("Adwaita") }
                                   : QStringList { QStringLiteral("WhiteSur"), QStringLiteral("breeze"), QStringLiteral("Adwaita") };
    for (const QString& t : tries) {
        if (themeExists(t)) { QIcon::setThemeName(t); break; }
    }
    QIcon::setFallbackThemeName(QStringLiteral("hicolor"));
}

// One Matinee per person (Ben: "only one matinee allowed to run at a
// time"). A start while one runs hands over what it was asked for (the
// launcher's activation token, then `title N` or `show`) on a socket in
// $XDG_RUNTIME_DIR and quits; the running one shows, raises and focuses its
// window (xdg-activation on Wayland: Qt uses XDG_ACTIVATION_TOKEN when the
// window asks to be activated). A lock file next to the socket keeps two
// starts at the same moment from both opening. Tests never take part
// (MATINEE_TEST, --screenshot; a private XDG_RUNTIME_DIR has its own).
static QString runtimeDir()
{
    QString dir = QString::fromLocal8Bit(qgetenv("XDG_RUNTIME_DIR"));
    return dir.isEmpty() ? QDir::tempPath() : dir;
}
static QString ipcPath() { return runtimeDir() + QStringLiteral("/matinee-desktop.sock"); }
static bool testing()
{
    return !qgetenv("MATINEE_TEST").isEmpty() || !qgetenv("MATINEE_SCREENSHOT").isEmpty();
}
static QList<QByteArray> handOverMessages()
{
    QList<QByteArray> out;
    for (const char* v : { "XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID" }) {
        const QByteArray t = qgetenv(v);
        if (!t.isEmpty() && !t.contains('\n')) out << QByteArray("env ") + v + ' ' + t;
    }
    const QByteArray title = qgetenv("MATINEE_OPEN_TITLE");
    out << (title.toInt() > 0 ? "title " + title : QByteArray("show"));
    return out;
}
static bool handToRunning()
{
    QLocalSocket s;
    s.connectToServer(ipcPath());
    if (!s.waitForConnected(500)) return false;
    for (const QByteArray& m : handOverMessages()) s.write(m + '\n');
    s.flush();
    s.waitForBytesWritten(1000);
    s.disconnectFromServer();
    return true;
}
static void listenForOthers(QQmlApplicationEngine* engine)
{
    QLocalServer::removeServer(ipcPath());
    auto* server = new QLocalServer(engine);
    server->setSocketOptions(QLocalServer::UserAccessOption);
    if (!server->listen(ipcPath())) {
        qWarning("matinee: can't listen on %s: %s", qPrintable(ipcPath()), qPrintable(server->errorString()));
        return;
    }
    QObject::connect(server, &QLocalServer::newConnection, server, [server, engine] {
        while (QLocalSocket* c = server->nextPendingConnection()) {
            QObject::connect(c, &QLocalSocket::disconnected, c, &QObject::deleteLater);
            QObject::connect(c, &QLocalSocket::readyRead, c, [c, engine] {
                while (c->canReadLine()) {
                    const QByteArray line = c->readLine().trimmed();
                    if (engine->rootObjects().isEmpty()) return;
                    QObject* root = engine->rootObjects().first();
                    if (line.startsWith("env ")) {
                        // The new start's activation token: this window may take the focus.
                        const QList<QByteArray> kv = line.mid(4).split(' ');
                        if (kv.size() == 2 && (kv[0] == "XDG_ACTIVATION_TOKEN" || kv[0] == "DESKTOP_STARTUP_ID"))
                            qputenv(kv[0].constData(), kv[1]);
                    } else if (line == "show") {
                        QMetaObject::invokeMethod(root, "openFromOutside", Q_ARG(QVariant, 0));
                    } else if (line.startsWith("title ")) {
                        bool ok = false;
                        const int id = line.mid(6).toInt(&ok);
                        if (ok) QMetaObject::invokeMethod(root, "openFromOutside", Q_ARG(QVariant, id));
                    }
                }
            });
        }
    });
}

int matinee_run(const QString& url, const QString& importPath)
{
    // Already running: hand over and quit. The lock is held for this
    // process's life; while another start holds it (still starting up),
    // keep trying to reach it for a few seconds.
    static QLockFile* lock = nullptr;
    if (!testing()) {
        if (handToRunning()) return 0;
        lock = new QLockFile(runtimeDir() + QStringLiteral("/matinee-desktop.lock"));
        lock->setStaleLockTime(0);
        for (int i = 0; !lock->tryLock(0); i++) {
            if (handToRunning()) return 0;
            if (i >= 30) { qWarning("matinee: another Matinee holds the lock but doesn't answer; starting anyway"); break; }
            QThread::msleep(200);
        }
    }
    qmlRegisterType<GlobalMenuBar>("GlobalMenu", 1, 0, "GlobalMenuBar");
    qmlRegisterType<MpvGlView>("MatineeMpv", 1, 0, "MpvGlView");
    auto* engine = new QQmlApplicationEngine;
    engine->setNetworkAccessManagerFactory(new SignedInNamFactory);
    engine->addImageProvider(QStringLiteral("icon"), new IconProvider);
    if (!importPath.isEmpty()) engine->addImportPath(importPath);
    engine->load(QUrl(url));
    if (engine->rootObjects().isEmpty()) return 1;
    if (!testing()) listenForOthers(engine);
    restoreLaunchEnv();
    return QGuiApplication::exec();
}

void matinee_grab_windows(const QString& path)
{
    int n = 0;
    QList<QQuickWindow*> wins;
    for (QWindow* w : QGuiApplication::topLevelWindows())
        if (auto* q = qobject_cast<QQuickWindow*>(w); q && q->isVisible()) wins << q;
    std::stable_sort(wins.begin(), wins.end(), [](QQuickWindow* a, QQuickWindow* b) { return a->width() * a->height() > b->width() * b->height(); });
    for (QQuickWindow* q : wins) {
        QString out = path;
        if (n > 0) out.replace(QStringLiteral(".png"), QStringLiteral("-%1.png").arg(n));
        q->grabWindow().save(out);
        n++;
    }
}

void matinee_set_auth(const QString& server, const QString& cookie)
{
    QMutexLocker l(&g_authLock);
    g_server = server;
    g_cookie = cookie.toUtf8();
}

#ifdef Q_OS_LINUX
static QDBusPendingCall screensaverCall(const QString& method, const QVariantList& args)
{
    QDBusMessage m = QDBusMessage::createMethodCall(QStringLiteral("org.freedesktop.ScreenSaver"), QStringLiteral("/org/freedesktop/ScreenSaver"),
                                                    QStringLiteral("org.freedesktop.ScreenSaver"), method);
    m.setArguments(args);
    return QDBusConnection::sessionBus().asyncCall(m);
}

void matinee_inhibit_idle(bool on)
{
    // The desktop's screensaver interface (hearth's idle daemon and every
    // desktop answer it). Async messages: never waits on the bus.
    static uint cookie = 0;
    static bool held = false;
    if (on == held) return;
    held = on;
    if (on) {
        auto* w = new QDBusPendingCallWatcher(screensaverCall(QStringLiteral("Inhibit"), { QStringLiteral("matinee"), QStringLiteral("Playing a video") }), qApp);
        QObject::connect(w, &QDBusPendingCallWatcher::finished, [w] {
            QDBusPendingReply<uint> r = *w;
            if (!r.isError()) {
                cookie = r.value();
                // Stopped before the answer came.
                if (!held) { screensaverCall(QStringLiteral("UnInhibit"), { cookie }); cookie = 0; }
            }
            w->deleteLater();
        });
    } else if (cookie) {
        screensaverCall(QStringLiteral("UnInhibit"), { cookie });
        cookie = 0;
    }
}
#else
void matinee_inhibit_idle(bool) {}
#endif
