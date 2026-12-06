# Homebrew cask template for Matinee.
# The Release workflow fills in the version and SHA-256 checksums and updates
# both `Casks/matinee.rb` in this repository (usable directly as a tap) and
# `benwbooth/homebrew-tap` when configured.
cask "matinee" do
  arch arm: "arm64", intel: "x86_64"

  version "@VERSION@"
  sha256 arm:   "@SHA_ARM@",
         intel: "@SHA_INTEL@"

  url "https://github.com/@REPO@/releases/download/@TAG@/Matinee-#{version}-macos-#{arch}.dmg"
  name "Matinee"
  desc "Stremio-style home media app with direct libmpv playback, scheduled pre-downloads, accounts, requests, and family mode"
  homepage "https://github.com/@REPO@"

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
