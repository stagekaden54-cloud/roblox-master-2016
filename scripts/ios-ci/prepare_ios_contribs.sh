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
  rm -rf build-ios
  # Autotools cross-compiles for iOS routinely miss socket feature tests.
  cmake -S . -B build-ios \
    -DCMAKE_SYSTEM_NAME=iOS \
    -DCMAKE_OSX_SYSROOT=iphoneos \
    -DCMAKE_OSX_ARCHITECTURES=arm64 \
    -DCMAKE_OSX_DEPLOYMENT_TARGET="$MIN_IOS" \
    -DCMAKE_INSTALL_PREFIX="$CURL_PREFIX" \
    -DBUILD_SHARED_LIBS=OFF \
    -DBUILD_CURL_EXE=OFF \
    -DCURL_USE_SECTRANSP=ON \
    -DCURL_DISABLE_LDAP=ON \
    -DUSE_LIBIDN2=OFF \
    -DUSE_NGHTTP2=OFF \
    -DCURL_BROTLI=OFF \
    -DCURL_ZSTD=OFF \
    -DCURL_USE_LIBPSL=OFF
  cmake --build build-ios --parallel "$(sysctl -n hw.ncpu)"
  cmake --install build-ios
  popd >/dev/null
}

stage_libwww() {
  local dest="$CONTRIB_PATH/w3c-libwww-5.4.0"
  if [[ -f "$dest/Library/src/wwwsys.h" && -f "$dest/Library/src/wwwconf.h" && -f "$dest/Library/src/HTTrace.c" && -f "$dest/Library/src/HTParse.c" ]]; then
    echo "w3c-libwww already prepared"
    return
  fi
  local archive="$WORKDIR/w3c-libwww-5.4.0.tgz"
  curl --fail --location --retry 3 --proto '=https' --proto-redir '=https' \
    https://www.w3.org/Library/Distribution/old/w3c-libwww-5.4.0.tgz -o "$archive"
  rm -rf "$WORKDIR/w3c-extract" "$dest"
  mkdir -p "$WORKDIR/w3c-extract"
  tar -xzf "$archive" -C "$WORKDIR/w3c-extract"
  local extracted="$WORKDIR/w3c-extract/w3c-libwww-5.4.0"
  test -f "$extracted/Library/src/wwwsys.h"
  test -f "$extracted/Library/src/HTParse.c"
  test -f "$extracted/Library/src/HTTrace.c"
  cp -R "$extracted" "$dest"
  pushd "$dest" >/dev/null
  chmod +x configure
  # Old libwww configure looks for gcc and cannot create executables on
  # modern Xcode unless CC/CFLAGS point at the macOS SDK.
  if ! CC="$(xcrun --sdk macosx --find clang)" \
      CFLAGS="-isysroot $(xcrun --sdk macosx --show-sdk-path)" \
      ./configure --disable-shared --without-zlib --without-mysql; then
    echo "libwww configure failed; writing a Darwin wwwconf.h fallback"
    cat > wwwconf.h <<'EOF'
#define STDC_HEADERS 1
#define HAVE_STDIO_H 1
#define HAVE_STRING_H 1
#define HAVE_STRINGS_H 1
#define HAVE_STDLIB_H 1
#define HAVE_UNISTD_H 1
#define HAVE_SYS_TYPES_H 1
#define HAVE_SYS_STAT_H 1
#define HAVE_SYS_TIME_H 1
#define HAVE_SYS_SOCKET_H 1
#define HAVE_SYS_SELECT_H 1
#define HAVE_SYS_IOCTL_H 1
#define HAVE_SYS_FILE_H 1
#define HAVE_SYS_RESOURCE_H 1
#define HAVE_FCNTL_H 1
#define HAVE_LIMITS_H 1
#define HAVE_SYS_WAIT_H 1
#define HAVE_ERRNO_H 1
#define HAVE_CTYPE_H 1
#define HAVE_TIME_H 1
#define HAVE_DIRENT_H 1
#define HAVE_PWD_H 1
#define HAVE_GRP_H 1
#define HAVE_NETDB_H 1
#define HAVE_NETINET_IN_H 1
#define HAVE_NETINET_TCP_H 1
#define HAVE_ARPA_INET_H 1
#define HAVE_SYSLOG_H 1
#define HAVE_TERMIOS_H 1
#define HAVE_MEMORY_H 1
#define HAVE_STRCHR 1
#define HAVE_MEMCPY 1
#define HAVE_STRERROR 1
EOF
  fi
  test -f wwwconf.h
  cp wwwconf.h Library/src/wwwconf.h
  popd >/dev/null
}

build_openssl
build_curl
stage_libwww
python3 "$ROOT/scripts/ios-ci/generate_ios_sdk_stubs.py" "$CONTRIB_PATH"

test -f "$OPENSSL_PREFIX/lib/libcrypto.a"
test -f "$OPENSSL_PREFIX/lib/libssl.a"
test -f "$CURL_PREFIX/lib/libcurl.a"
test -f "$CONTRIB_PATH/w3c-libwww-5.4.0/Library/src/wwwsys.h"
test -f "$CONTRIB_PATH/w3c-libwww-5.4.0/Library/src/wwwconf.h"
test -f "$CONTRIB_PATH/w3c-libwww-5.4.0/Library/src/HTTrace.c"
test -f "$CONTRIB_PATH/iOS/Crashlytics/Crashlytics.framework/Crashlytics"
test -f "$CONTRIB_PATH/iOS/GoogleAnalyticsSDK/GoogleAnalyticsServicesiOS_3.08/libGoogleAnalyticsServices.a"
echo "iOS contribs ready at $CONTRIB_PATH"
