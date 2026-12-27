# ControllerEverywhere for Homebrew, on a Mac:
#   brew install --cask sanford/tap/controllereverywhere
# Homebrew installs it and it updates itself after that, so the cask says
# auto_updates, and `brew upgrade` leaves it alone.
# scripts/release-tap.sh writes the version and checksum at each release.
cask "controllereverywhere" do
  version "@VERSION@"
  sha256 "@SHA@"

  url "https://github.com/sanford/ControllerEverywhere/releases/download/v#{version}/ControllerEverywhere.dmg",
      verified: "github.com/sanford/ControllerEverywhere/"
  name "ControllerEverywhere"
  desc "Use the whole computer with a game controller"
  homepage "https://www.controllereverywhere.com/"

  livecheck do
    url :url
    strategy :github_latest
  end

  auto_updates true
  depends_on arch: :arm64
  depends_on macos: ">= :ventura"

  app "ControllerEverywhere.app"

  uninstall quit:       "com.controllereverywhere.mac",
            login_item: "ControllerEverywhere"

  zap trash: [
    "~/Library/Application Support/ControllerEverywhere",
    "~/Library/Caches/velopack/ControllerEverywhere",
    "~/Library/Logs/velopack_ControllerEverywhere.log",
  ]
end
