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
  local src="$WORKDIR/openssl-1.0.2u"
  if [[ ! -d "$src" ]]; then
    curl --fail --location --retry 3 --proto '=https' --proto-redir '=https' \
      https://www.openssl.org/source/old/1.0.2/openssl-1.0.2u.tar.gz -o "$WORKDIR/openssl-1.0.2u.tar.gz"
    tar -xzf "$WORKDIR/openssl-1.0.2u.tar.gz" -C "$WORKDIR"
  fi
  pushd "$src" >/dev/null
  make distclean >/dev/null 2>&1 || true
  export CC="$(xcrun --sdk iphoneos --find clang)"
  export CROSS_TOP="$(dirname "$(dirname "$(xcrun --sdk iphoneos --find clang)")")"
  # CROSS_TOP/CROSS_SDK are used by OpenSSL's iphoneos-cross target.
  export CROSS_TOP="/Applications/Xcode.app/Contents/Developer/Platforms/iPhoneOS.platform/Developer"
  export CROSS_SDK="iPhoneOS.sdk"
  ./Configure iphoneos-cross no-shared no-asm --openssldir="$OPENSSL_PREFIX" >/dev/null
  # Modern clang is stricter about this 2016-era Configure output.
  perl -i -pe 's/^CFLAG=(.*)/CFLAG=$1 -Wno-error=implicit-function-declaration -Wno-error=implicit-int -fPIC -miphoneos-version-min='"$MIN_IOS"'/' Makefile
  make -j"$(sysctl -n hw.ncpu)" build_libs
  mkdir -p "$OPENSSL_PREFIX/lib" "$OPENSSL_PREFIX/include"
  cp libcrypto.a libssl.a "$OPENSSL_PREFIX/lib/"
  rm -rf "$OPENSSL_PREFIX/include/openssl"
  cp -R include/openssl "$OPENSSL_PREFIX/include/"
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
  export CFLAGS="-arch arm64 -isysroot $SDK -miphoneos-version-min=$MIN_IOS -fPIC"
  export LDFLAGS="-arch arm64 -isysroot $SDK -miphoneos-version-min=$MIN_IOS"
  ./configure \
    --host=aarch64-apple-darwin \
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
    --without-ssl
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
