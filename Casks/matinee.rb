# Homebrew cask template for Matinee.
# The Release workflow fills in the version and SHA-256 checksums and updates
# both `Casks/matinee.rb` in this repository (usable directly as a tap) and
# `benwbooth/homebrew-tap` when configured.
cask "matinee" do
  arch arm: "arm64", intel: "x86_64"

  version "0.1.0"
  sha256 arm:   "c59443cf5b3386875236229d65c5659ad059f02a6b3cc155cd7be696ea0fdac6",
         intel: "64cbabe1a8e09d8735fd3cf14cb90add938aa1a8b5ac40e7d714c85599bbea95"

  url "https://github.com/benwbooth/matinee/releases/download/v0.1.0/Matinee-#{version}-macos-#{arch}.dmg"
  name "Matinee"
  desc "Stremio-style home media app with direct libmpv playback, scheduled pre-downloads, accounts, requests, and family mode"
  homepage "https://github.com/benwbooth/matinee"

  depends_on macos: ">= :ventura"

  app "Matinee.app"
  binary "#{appdir}/Matinee.app/Contents/MacOS/matinee-desktop"

  # Ad-hoc signed (not notarized by Apple): clear quarantine so macOS opens it cleanly.
  postflight do
    system_command "/usr/bin/xattr",
                   args: ["-dr", "com.apple.quarantine", "#{appdir}/Matinee.app"]
  end

  zap trash: [
    "~/.config/matinee-desktop",
    "~/.cache/matinee-desktop",
    "~/Library/Preferences/io.github.benwbooth.Matinee.plist",
  ]
end
