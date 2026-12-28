#!/usr/bin/env bash
# Keep one persistent local signing identity. Never print signing credentials.
set -euo pipefail
cd "$(dirname "$0")"
umask 077
keys="${XDG_DATA_HOME:-$HOME/.local/share}/rustube-signing"
if [[ ${1:-} == init ]]; then
    mkdir -p "$(dirname "$keys")"
    mkdir -m 700 "$keys"
    openssl rand -hex 32 > "$keys/password"
    keytool -genkeypair -keystore "$keys/release.p12" -storetype PKCS12 \
        -storepass:file "$keys/password" -alias rustube -keyalg RSA -keysize 4096 \
        -validity 12000 -dname "CN=Rustube, O=Rustube"
    echo "Back up the signing directory securely: $keys"
    exit 0
fi
export RUSTUBE_KEYSTORE="$keys/release.p12" RUSTUBE_KEY_ALIAS=rustube
export RUSTUBE_STORE_PASSWORD
RUSTUBE_STORE_PASSWORD=$(cat "$keys/password")
export RUSTUBE_KEY_PASSWORD="$RUSTUBE_STORE_PASSWORD"
exec bash build.sh "${1:-all}" release
