#!/usr/bin/env bash
# Prepare iOS third-party libraries expected by RobloxMobile.xcodeproj.
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: $0 CONTRIB_PATH" >&2
  exit 2
fi

CONTRIB_PATH="$1"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
WORKDIR="${RUNNER_TEMP:-/tmp}/ios-contrib-build"
mkdir -p "$CONTRIB_PATH" "$WORKDIR"

if [[ -d "$CONTRIB_PATH/SDL2.0.4" && ! -e "$CONTRIB_PATH/SDL2" ]]; then
  ln -s SDL2.0.4 "$CONTRIB_PATH/SDL2"
fi

OPENSSL_PREFIX="$CONTRIB_PATH/iOS/universal/openssl/openssl-1.0.2c"
CURL_PREFIX="$CONTRIB_PATH/iOS/universal/curl/curl-7.43.0"
SDK="$(xcrun --sdk iphoneos --show-sdk-path)"
MIN_IOS="12.0"

build_openssl() {
  if [[ -f "$OPENSSL_PREFIX/lib/libcrypto.a" && -f "$OPENSSL_PREFIX/lib/libssl.a" && -f "$OPENSSL_PREFIX/include/openssl/ssl.h" ]]; then
    echo "OpenSSL already prepared"
    return
  fi
  local src="$WORKDIR/openssl-1.1.1w"
  if [[ ! -d "$src" ]]; then
    curl --fail --location --retry 3 --proto '=https' --proto-redir '=https' \
      https://github.com/openssl/openssl/releases/download/OpenSSL_1_1_1w/openssl-1.1.1w.tar.gz -o "$WORKDIR/openssl-1.1.1w.tar.gz"
    tar -xzf "$WORKDIR/openssl-1.1.1w.tar.gz" -C "$WORKDIR"
  fi
  pushd "$src" >/dev/null
  make distclean >/dev/null 2>&1 || true
  ./Configure ios64-xcrun no-shared no-asm --prefix="$OPENSSL_PREFIX" --openssldir="$OPENSSL_PREFIX" -miphoneos-version-min="$MIN_IOS"
  make -j"$(sysctl -n hw.ncpu)"
  make install_sw
  popd >/dev/null
}

build_curl() {
  if [[ -f "$CURL_PREFIX/lib/libcurl.a" && -f "$CURL_PREFIX/include/curl/curl.h" ]]; then
    echo "curl already prepared"
    return
  fi
  local src="$WORKDIR/curl-7.88.1"
  if [[ ! -d "$src" ]]; then
    curl --fail --location --retry 3 --proto '=https' --proto-redir '=https' \
      https://curl.se/download/curl-7.88.1.tar.gz -o "$WORKDIR/curl-7.88.1.tar.gz"
    tar -xzf "$WORKDIR/curl-7.88.1.tar.gz" -C "$WORKDIR"
  fi
  pushd "$src" >/dev/null
  make distclean >/dev/null 2>&1 || true
  export CC="$(xcrun --sdk iphoneos --find clang)"
  export CFLAGS="-arch arm64 -isysroot $SDK -miphoneos-version-min=$MIN_IOS -fPIC -DHAVE_FCNTL_O_NONBLOCK=1"
  export LDFLAGS="-arch arm64 -isysroot $SDK -miphoneos-version-min=$MIN_IOS"
  # Cross-compiling for iOS cannot run feature tests, so seed the non-blocking
  # socket check that curl otherwise leaves unset.
  ./configure \
    --host=arm-apple-darwin \
    --prefix="$CURL_PREFIX" \
    --enable-static \
    --disable-shared \
    --disable-ldap \
    --disable-ldaps \
    --without-libpsl \
    --without-libidn2 \
    --without-nghttp2 \
    --without-brotli \
    --without-zstd \
    --with-secure-transport \
    curl_cv_func_fcntl_o_nonblock=yes
  make -j"$(sysctl -n hw.ncpu)"
  make install
  popd >/dev/null
}

build_openssl
build_curl
python3 "$ROOT/scripts/ios-ci/generate_ios_sdk_stubs.py" "$CONTRIB_PATH"

test -f "$OPENSSL_PREFIX/lib/libcrypto.a"
test -f "$OPENSSL_PREFIX/lib/libssl.a"
test -f "$CURL_PREFIX/lib/libcurl.a"
test -f "$CONTRIB_PATH/iOS/Crashlytics/Crashlytics.framework/Crashlytics"
test -f "$CONTRIB_PATH/iOS/GoogleAnalyticsSDK/GoogleAnalyticsServicesiOS_3.08/libGoogleAnalyticsServices.a"
echo "iOS contribs ready at $CONTRIB_PATH"
