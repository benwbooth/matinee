use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

fn main() {
    // The dev shell links a merged Qt tree at .qt-env; elsewhere set QMAKE
    // or put qmake on PATH.
    if std::env::var_os("QMAKE").is_none() {
        let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        let local = manifest.join(".qt-env").join("bin").join("qmake");
        if local.exists() {
            std::env::set_var("QMAKE", &local);
        }
    }
    println!("cargo::rerun-if-env-changed=QMAKE");
    println!("cargo::rerun-if-changed=include");
    println!("cargo::rerun-if-changed=cpp");
    println!("cargo::rerun-if-changed=qml");
    let qmake = std::env::var("QMAKE").unwrap_or_else(|_| "qmake6".into());
    let query = |var: &str| {
        std::process::Command::new(&qmake)
            .args(["-query", var])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    };
    if let Some(qml) = query("QT_INSTALL_QML") {
        println!("cargo::rustc-env=MATINEE_QT_QML={qml}");
    }
    if let Some(p) = query("QT_INSTALL_PLUGINS") {
        println!("cargo::rustc-env=MATINEE_QT_PLUGINS={p}");
    }
    check_text_rendering();

    // Every QML file in qml/ (Theme, Async, Help and App are singletons).
    let mut files: Vec<String> = std::fs::read_dir("qml")
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "qml").unwrap_or(false))
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    files.sort();
    let singletons = ["Theme.qml", "Async.qml", "Help.qml", "App.qml"];
    let qml_files: Vec<QmlFile> = files
        .iter()
        .map(|f| {
            let name = std::path::Path::new(f).file_name().unwrap().to_string_lossy().into_owned();
            QmlFile::from(f.as_str()).singleton(singletons.contains(&name.as_str()))
        })
        .collect();

    // Qt's private QPA headers, for the global menu bar (GlobalMenuBar): in
    // QT_INSTALL_HEADERS on Linux, or inside the frameworks on macOS.
    let qpa_headers: Vec<std::path::PathBuf> = query("QT_VERSION")
        .and_then(|v| {
            let mut roots = Vec::new();
            if let Some(h) = query("QT_INSTALL_HEADERS") {
                let h = std::path::PathBuf::from(h);
                roots.push((h.join("QtGui"), h.join("QtCore")));
            }
            if let Some(libs) = query("QT_INSTALL_LIBS") {
                let libs = std::path::PathBuf::from(libs);
                roots.push((libs.join("QtGui.framework/Headers"), libs.join("QtCore.framework/Headers")));
            }
            for (gui, core) in roots {
                let gui = gui.join(&v);
                let core = core.join(&v);
                if gui.join("QtGui/qpa/qplatformmenu.h").is_file() {
                    return Some(vec![gui.join("QtGui"), gui, core.join("QtCore"), core]);
                }
            }
            None
        })
        .unwrap_or_default();
    // libmpv's headers and library search path (the player's picture); Rust links it (src/mpv.rs).
    println!("cargo::rerun-if-env-changed=MPV_DIR");
    let mut mpv_includes: Vec<std::path::PathBuf> = std::process::Command::new("pkg-config")
        .args(["--cflags-only-I", "mpv"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().filter_map(|f| f.strip_prefix("-I")).map(std::path::PathBuf::from).collect())
        .unwrap_or_default();
    if let Ok(o) = std::process::Command::new("pkg-config").args(["--libs-only-L", "mpv"]).output() {
        for f in String::from_utf8_lossy(&o.stdout).split_whitespace() {
            if let Some(dir) = f.strip_prefix("-L") {
                println!("cargo::rustc-link-search=native={dir}");
            }
        }
    }
    if let Ok(mpv_dir) = std::env::var("MPV_DIR") {
        let root = std::path::PathBuf::from(&mpv_dir);
        let inc = root.join("include");
        if inc.is_dir() {
            mpv_includes.push(inc);
        }
        let lib = root.join("lib");
        if lib.is_dir() {
            println!("cargo::rustc-link-search=native={}", lib.display());
        }
        println!("cargo::rustc-link-search=native={}", root.display());
    }

    let mut builder = CxxQtBuilder::new_qml_module(QmlModule::new("Matinee").qml_files(qml_files))
        .crate_include_root(None)
        .include_dir("include")
        .qt_module("Quick")
        .qt_module("QuickControls2")
        // Posters and artwork from the server, signed in (cpp/native.cpp).
        .qt_module("Network")
        // The player's picture (mpv's OpenGL render API).
        .qt_module("OpenGL")
        .cpp_file("cpp/native.cpp")
        // The menus in the desktop's global menu bar (moc runs on the header).
        .cpp_file("include/global_menu.h")
        .cpp_file("cpp/global_menu.cpp")
        .cpp_file("include/mpv_gl.h")
        .cpp_file("cpp/mpv_gl.cpp")
        .files(["src/bridge.rs", "src/mpv.rs"]);
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        builder = builder.qt_module("DBus");
    }
    let builder = unsafe {
        builder.cc_builder(|cc| {
            cc.includes(&qpa_headers);
            cc.includes(&mpv_includes);
            cc.define("MATINEE_VERSION", Some(format!("{:?}", env!("CARGO_PKG_VERSION")).as_str()));
        })
    };
    builder.build();
}

/// Ben's rule: native text everywhere (the app also sets it globally; this
/// catches controls that override it).
fn check_text_rendering() {
    let Ok(rd) = std::fs::read_dir("qml") else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(src) = std::fs::read_to_string(&p) else { continue };
        if src.contains("Text.QtRendering") || src.contains("Text.CurveRendering") {
            panic!("{}: use Text.NativeRendering (native text rendering is required)", p.display());
        }
    }
}
