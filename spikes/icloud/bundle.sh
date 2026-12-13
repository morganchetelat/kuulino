#!/bin/sh
# Builds KuulinoICloud.app, embeds the provisioning profile and signs it with
# the iCloud Documents entitlements.
#
#   PROFILE=path/to/profile.provisionprofile ./bundle.sh
#
# Without PROFILE the app is signed without entitlements: it runs, but iCloud
# returns no container (macOS kills an app whose restricted entitlements are
# not backed by an embedded profile).
set -eu
cd "$(dirname "$0")"

TEAM_ID=${TEAM_ID:-VC8DWH4753}
BUNDLE_ID=${BUNDLE_ID:-com.morganchetelat.kuulino}
CONTAINER=${CONTAINER:-iCloud.$BUNDLE_ID}
IDENTITY=${IDENTITY:-"Apple Development: Morgan Chtelat (Y649M57SJG)"}
PROFILE=${PROFILE:-}

APP=target/KuulinoICloud.app
cargo build --release

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS"
cp target/release/kuulino-icloud "$APP/Contents/MacOS/kuulino-icloud"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
  <key>CFBundleName</key><string>KuulinoICloud</string>
  <key>CFBundleExecutable</key><string>kuulino-icloud</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSUIElement</key><true/>
</dict>
</plist>
EOF

if [ -z "$PROFILE" ]; then
  echo "PROFILE absent : signature sans entitlements, iCloud ne sera pas accessible." >&2
  codesign --force --sign "$IDENTITY" "$APP"
  exit 0
fi

cp "$PROFILE" "$APP/Contents/embedded.provisionprofile"

cat > target/entitlements.plist <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>com.apple.application-identifier</key><string>$TEAM_ID.$BUNDLE_ID</string>
  <key>com.apple.developer.team-identifier</key><string>$TEAM_ID</string>
  <key>com.apple.developer.icloud-container-identifiers</key>
  <array><string>$CONTAINER</string></array>
  <key>com.apple.developer.ubiquity-container-identifiers</key>
  <array><string>$CONTAINER</string></array>
  <key>com.apple.developer.icloud-services</key>
  <array><string>CloudDocuments</string></array>
</dict>
</plist>
EOF

codesign --force --sign "$IDENTITY" --entitlements target/entitlements.plist "$APP"
codesign --verify --strict --verbose=2 "$APP"
echo "OK : $APP"
