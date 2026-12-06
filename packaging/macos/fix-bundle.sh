#!/bin/bash
# Makes a Matinee.app built against Homebrew's Qt and libmpv self-contained,
# after macdeployqt. Copies any remaining transitive Homebrew dylibs (from
# libmpv/ffmpeg), rewrites every reference to @rpath, strips build-machine
# rpaths, and ad-hoc codesigns the bundle.
#
#   packaging/macos/fix-bundle.sh dist/Matinee.app
set -euo pipefail

app=$1
frameworks="$app/Contents/Frameworks"
mkdir -p "$frameworks"
# Unused Qt SQL driver plugins reference optional ODBC/Mimer/Postgres libs not installed on the runner.
rm -rf "$app/Contents/PlugIns/sqldrivers"

bundled() {
    case $1 in
        *.framework/*) echo "${1##*/lib/}" | sed -E 's|^.*/([^/]+\.framework/)|\1|' ;;
        *) basename "$1" ;;
    esac
}

# Iteratively copy any Homebrew dylibs not already bundled by macdeployqt
# (e.g. libmpv and its transitive ffmpeg/libass/etc. dependencies).
while true; do
    copied=0
    while IFS= read -r file; do
        file "$file" | grep -q 'Mach-O' || continue
        while IFS= read -r dep; do
            case $dep in
                /opt/homebrew/* | /usr/local/*)
                    rel=$(bundled "$dep")
                    dest="$frameworks/$rel"
                    if [ ! -e "$dest" ]; then
                        case $dep in
                            *.framework/*)
                                echo "Missing framework: $dep (in $file)" >&2
                                exit 1 ;;
                            *)
                                cp -L "$dep" "$dest"
                                chmod u+w "$dest"
                                copied=$((copied + 1)) ;;
                        esac
                    fi ;;
            esac
        done < <(otool -L "$file" | tail -n +2 | awk '{print $1}')
    done < <(find "$app" -type f)
    [ "$copied" -eq 0 ] && break
done

find "$app" -type f | while IFS= read -r file; do
    file "$file" | grep -q 'Mach-O' || continue
    chmod u+w "$file" 2>/dev/null || true
    changes=()
    while IFS= read -r dep; do
        case $dep in
            @executable_path/../Frameworks/*) to="@rpath/${dep#@executable_path/../Frameworks/}" ;;
            @loader_path/*)
                rel=$(basename "$dep")
                if [ -e "$frameworks/$rel" ]; then
                    to="@rpath/$rel"
                else
                    continue
                fi ;;
            /opt/homebrew/* | /usr/local/*)
                to="@rpath/$(bundled "$dep")"
                [ -e "$frameworks/${to#@rpath/}" ] || { echo "Not bundled: $dep (in $file)" >&2; exit 1; } ;;
            *) continue ;;
        esac
        changes+=(-change "$dep" "$to")
    done < <(otool -L "$file" | tail -n +2 | awk '{print $1}')
    while IFS= read -r path; do
        changes+=(-delete_rpath "$path")
    done < <(otool -l "$file" | grep -A2 LC_RPATH | awk '$1 == "path" && $2 ~ /^\// {print $2}')
    id=$(otool -D "$file" | tail -n +2)
    case $id in
        /opt/homebrew/* | /usr/local/* | @executable_path/*) changes+=(-id "@rpath/$(bundled "$id")") ;;
    esac
    if [ ${#changes[@]} -gt 0 ]; then
        install_name_tool "${changes[@]}" "$file" 2>/dev/null
    fi
done

add_rpath() {
    otool -l "$1" | grep -A2 LC_RPATH | grep -q "path $2 " || install_name_tool -add_rpath "$2" "$1" 2>/dev/null
}
add_rpath "$app/Contents/MacOS/matinee-desktop" "@executable_path/../Frameworks"

left=$(find "$app" -type f -exec sh -c 'file "$1" | grep -q Mach-O && { otool -L "$1" | tail -n +2; otool -l "$1" | grep -A2 LC_RPATH; } | grep -E "/opt/homebrew|/usr/local" | sed "s|^|$1: |"' _ {} \;)
if [ -n "$left" ]; then
    echo "Still linked outside the app:" >&2
    echo "$left" >&2
    exit 1
fi

codesign --force --deep --sign - "$app"
codesign --verify --deep "$app"
