#!/usr/bin/env bash
# Prepare Android third-party libraries expected by the CMake NDK build.
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: $0 CONTRIB_PATH" >&2
  exit 2
fi

CONTRIB_PATH="$1"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
WORKDIR="${RUNNER_TEMP:-/tmp}/android-contrib-build"
NDK="${ANDROID_NDK:?ANDROID_NDK must point at the Android NDK}"
TOOLCHAIN="$NDK/toolchains/arm-linux-androideabi-4.9/prebuilt/linux-x86_64"
SYSROOT="$NDK/platforms/android-15/arch-arm"
ABI_PREFIX="$CONTRIB_PATH/android/arm"

mkdir -p "$CONTRIB_PATH" "$WORKDIR" "$ABI_PREFIX"

if [[ ! -x "$TOOLCHAIN/bin/arm-linux-androideabi-gcc" ]]; then
  echo "NDK GCC toolchain was not found at $TOOLCHAIN" >&2
  exit 1
fi

GNUSTL="$NDK/sources/cxx-stl/gnu-libstdc++/4.9"
export PATH="$TOOLCHAIN/bin:$PATH"
export CC=arm-linux-androideabi-gcc
export CXX=arm-linux-androideabi-g++
export AR=arm-linux-androideabi-ar
export RANLIB=arm-linux-androideabi-ranlib
export STRIP=arm-linux-androideabi-strip
export ANDROID_NDK_ROOT="$NDK"
export ANDROID_NDK="$NDK"
export ANDROID_DEV="$SYSROOT/usr"
export CFLAGS="--sysroot=$SYSROOT -march=armv7-a -mfloat-abi=softfp -mfpu=vfpv3-d16 -fPIC"
export CXXFLAGS="$CFLAGS -I$GNUSTL/include -I$GNUSTL/libs/armeabi-v7a/include -I$GNUSTL/include/backward"
export LDFLAGS="--sysroot=$SYSROOT -L$GNUSTL/libs/armeabi-v7a"
export LIBS="-lgnustl_static -lsupc++"

if [[ ! -f "$ANDROID_DEV/include/stdlib.h" ]]; then
  echo "Android sysroot headers were not found at $ANDROID_DEV" >&2
  exit 1
fi
if [[ ! -f "$GNUSTL/include/string" ]]; then
  echo "GNU STL headers were not found at $GNUSTL/include" >&2
  exit 1
fi

download() {
  local url="$1"
  local dest="$2"
  if [[ -f "$dest" ]]; then
    return
  fi
  curl --fail --location --retry 3 --proto '=https' --proto-redir '=https' "$url" -o "$dest"
}

prepare_boost() {
  local dest="$CONTRIB_PATH/boost_1_56_0"
  if [[ -f "$dest/boost/version.hpp" && -d "$dest/include/boost" ]]; then
    echo "Boost already prepared"
    return
  fi
  download "https://archives.boost.io/release/1.56.0/source/boost_1_56_0.tar.bz2" "$WORKDIR/boost_1_56_0.tar.bz2"
  rm -rf "$dest"
  tar -xjf "$WORKDIR/boost_1_56_0.tar.bz2" -C "$CONTRIB_PATH"
  grep -Eq '^#define BOOST_VERSION 105600' "$dest/boost/version.hpp"
  printf '#pragma once\n#define ROBLOX_BOOST_CONFIGS 1\n#define BOOST_ALL_NO_LIB 1\n' > "$dest/boost/config/user.hpp"
  mkdir -p "$dest/include"
  ln -sfn ../boost "$dest/include/boost"
}

prepare_sdl() {
  local dest="$CONTRIB_PATH/SDL2.0.4"
  if [[ -f "$dest/include/SDL_scancode.h" ]]; then
    ln -sfn SDL2.0.4 "$CONTRIB_PATH/SDL2"
    echo "SDL2 already prepared"
    return
  fi
  download "https://www.libsdl.org/release/SDL2-2.0.4.tar.gz" "$WORKDIR/SDL2-2.0.4.tar.gz"
  rm -rf "$WORKDIR/SDL2-2.0.4" "$dest"
  tar -xzf "$WORKDIR/SDL2-2.0.4.tar.gz" -C "$WORKDIR"
  mkdir -p "$dest/include"
  cp -R "$WORKDIR/SDL2-2.0.4/include/." "$dest/include/"
  ln -sfn SDL2.0.4 "$CONTRIB_PATH/SDL2"
}

prepare_openssl() {
  local dest="$ABI_PREFIX/openssl"
  if [[ -f "$dest/lib/libssl.a" && -f "$dest/lib/libcrypto.a" && -f "$dest/include/openssl/ssl.h" ]]; then
    echo "OpenSSL already prepared"
    return
  fi
  download "https://github.com/openssl/openssl/releases/download/OpenSSL_1_0_2u/openssl-1.0.2u.tar.gz" "$WORKDIR/openssl-1.0.2u.tar.gz"
  rm -rf "$WORKDIR/openssl-1.0.2u"
  tar -xzf "$WORKDIR/openssl-1.0.2u.tar.gz" -C "$WORKDIR"
  pushd "$WORKDIR/openssl-1.0.2u" >/dev/null
  make distclean >/dev/null 2>&1 || true
  ./Configure android-armv7 no-shared --prefix="$dest" --openssldir="$dest"
  make -j"$(nproc)"
  make install_sw
  popd >/dev/null
}

prepare_curl() {
  local dest="$ABI_PREFIX/curl"
  if [[ -f "$dest/lib/libcurl.a" && -f "$dest/include/curl/curl.h" ]]; then
    echo "curl already prepared"
    return
  fi
  download "https://curl.se/download/curl-7.43.0.tar.gz" "$WORKDIR/curl-7.43.0.tar.gz"
  rm -rf "$WORKDIR/curl-7.43.0"
  tar -xzf "$WORKDIR/curl-7.43.0.tar.gz" -C "$WORKDIR"
  pushd "$WORKDIR/curl-7.43.0" >/dev/null
  ./configure \
    --host=arm-linux-androideabi \
    --prefix="$dest" \
    --disable-shared \
    --enable-static \
    --with-sysroot="$SYSROOT" \
    --with-ssl="$ABI_PREFIX/openssl" \
    --without-zlib \
    --without-libidn \
    --without-librtmp \
    --disable-ldap \
    --disable-ldaps \
    --without-nghttp2
  make -j"$(nproc)"
  make install
  popd >/dev/null
}

prepare_libwww() {
  local dest="$CONTRIB_PATH/w3c-libwww-5.4.0"
  if [[ -f "$dest/Library/src/wwwsys.h" && -f "$dest/Library/src/wwwconf.h" && -f "$dest/Library/src/HTParse.c" ]]; then
    echo "w3c-libwww already prepared"
    return
  fi
  download "https://www.w3.org/Library/Distribution/old/w3c-libwww-5.4.0.tgz" "$WORKDIR/w3c-libwww-5.4.0.tgz"
  rm -rf "$WORKDIR/w3c-extract" "$dest"
  mkdir -p "$WORKDIR/w3c-extract"
  tar -xzf "$WORKDIR/w3c-libwww-5.4.0.tgz" -C "$WORKDIR/w3c-extract"
  cp -R "$WORKDIR/w3c-extract/w3c-libwww-5.4.0" "$dest"
  cat > "$dest/Library/src/wwwconf.h" <<'EOF'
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
#define HAVE_MEMORY_H 1
#define TIME_WITH_SYS_TIME 1
#define HAVE_STRCHR 1
#define HAVE_MEMCPY 1
#define HAVE_STRERROR 1
#define HAVE_STRFTIME 1
#define ERRNO_DONE 1
EOF
  cp "$dest/Library/src/wwwconf.h" "$dest/wwwconf.h"
}

prepare_breakpad() {
  local src_dest="$CONTRIB_PATH/google-breakpad/20MAY2014"
  local lib_dest="$ABI_PREFIX/google-breakpad/20MAY2014/lib"
  if [[ -f "$src_dest/src/client/linux/handler/exception_handler.h" && -f "$lib_dest/libbreakpad_client.a" ]]; then
    echo "Breakpad already prepared"
    return
  fi

  local src="$WORKDIR/breakpad"
  if [[ ! -d "$src/.git" ]]; then
    rm -rf "$src"
    git clone https://chromium.googlesource.com/breakpad/breakpad.git "$src"
  fi
  # Current Breakpad requires C++20; NDK r10e GCC 4.9 cannot compile that.
  local breakpad_rev
  breakpad_rev="$(git -C "$src" rev-list -n 1 --before='2014-05-21 00:00:00' HEAD)"
  test -n "$breakpad_rev"
  git -C "$src" checkout --force "$breakpad_rev"
  # An uninitialized Breakpad submodule can leave an empty lss directory.
  if [[ ! -f "$src/src/third_party/lss/linux_syscall_support.h" ]]; then
    rm -rf "$src/src/third_party/lss"
    git clone https://chromium.googlesource.com/linux-syscall-support "$src/src/third_party/lss"
    local lss_rev
    lss_rev="$(git -C "$src/src/third_party/lss" rev-list -n 1 --before='2014-05-21 00:00:00' HEAD)"
    if [[ -n "$lss_rev" ]]; then
      git -C "$src/src/third_party/lss" checkout --force "$lss_rev"
    fi
    test -f "$src/src/third_party/lss/linux_syscall_support.h"
  fi

  rm -rf "$src_dest"
  mkdir -p "$(dirname "$src_dest")" "$lib_dest"
  cp -R "$src" "$src_dest"

  pushd "$src" >/dev/null
  ./configure --host=arm-linux-androideabi --disable-tools --disable-processor
  # Only the client static library is needed; unit-test helpers are not.
  make -j"$(nproc)" src/client/linux/libbreakpad_client.a || make -j"$(nproc)"
  popd >/dev/null

  local built
  built="$(find "$src" -name 'libbreakpad_client.a' | head -n 1)"
  if [[ -z "$built" ]]; then
    echo "Breakpad client library was not produced" >&2
    exit 1
  fi
  cp "$built" "$lib_dest/libbreakpad_client.a"
}

prepare_boost
prepare_sdl
prepare_openssl
prepare_curl
prepare_libwww
prepare_breakpad

test -f "$CONTRIB_PATH/boost_1_56_0/include/boost/version.hpp"
test -f "$CONTRIB_PATH/SDL2/include/SDL_scancode.h"
test -f "$ABI_PREFIX/openssl/lib/libssl.a"
test -f "$ABI_PREFIX/openssl/lib/libcrypto.a"
test -f "$ABI_PREFIX/curl/lib/libcurl.a"
test -f "$CONTRIB_PATH/w3c-libwww-5.4.0/Library/src/HTParse.c"
test -f "$CONTRIB_PATH/google-breakpad/20MAY2014/src/client/linux/handler/exception_handler.h"
test -f "$ABI_PREFIX/google-breakpad/20MAY2014/lib/libbreakpad_client.a"
echo "Android contribs ready at $CONTRIB_PATH"
