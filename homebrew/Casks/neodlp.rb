cask "neodlp" do
  arch arm: "aarch64", intel: "x64"

  version "0.4.6"
  sha256 arm:   "9de3469a80f0abdd52d69952a0ab55246b665b91ecbbc25280ed63f1d597130f",
         intel: "3ded5313ecd1cd2ce9d469b95735f73783fe9e0f1938f304948cfd73b94d0cbc"

  # Not the DMG: Homebrew can't open it on macOS 27.2
  url "https://github.com/neosubhamoy/neodlp/releases/download/v#{version}/NeoDLP_#{arch}.app.tar.gz"
  name "NeoDLP"
  desc "Modern video/audio downloader based on yt-dlp with browser integration"
  homepage "https://neodlp.neosubhamoy.com/"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on formula: "aria2"
  depends_on macos: :monterey

  app "NeoDLP.app"

  # Remove NeoDLP from macOS quarantine (bypass "damaged file" and "unvarified developer" warnings)
  postflight_steps do
    run "/usr/bin/xattr",
        args:         ["-r", "-d", "com.apple.quarantine", "{{appdir}}/NeoDLP.app"],
        must_succeed: false
  end

  zap trash: [
    "~/Library/Application Support/Chromium/NativeMessagingHosts/com.neosubhamoy.neodlp.json",
    "~/Library/Application Support/com.neosubhamoy.neodlp",
    "~/Library/Application Support/Google/Chrome/NativeMessagingHosts/com.neosubhamoy.neodlp.json",
    "~/Library/Application Support/Mozilla/NativeMessagingHosts/com.neosubhamoy.neodlp.json",
    "~/Library/LaunchAgents/com.neosubhamoy.neodlp.plist",
    "~/Library/Logs/com.neosubhamoy.neodlp",
    "~/yt-dlp-plugins/bgutil-ytdlp-pot-provider",
  ]
end
