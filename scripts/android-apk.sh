#!/usr/bin/env bash
# Build an installable rugen APK (arm64-v8a).
#
#   scripts/android-apk.sh              debug APK
#   scripts/android-apk.sh release      release APK (unsigned unless a keystore is set)
#
# Needs: ANDROID_HOME (or ~/android-sdk), NDK, cargo-ndk, aarch64-linux-android,
# JDK 17+, and the Gradle wrapper under android/. Bundles motif/ and, when
# reference/mugen-1.1b1 is present, the MUGEN base data/ the engine needs.
set -euo pipefail
cd "$(dirname "$0")/.."

SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/android-sdk}}"
export ANDROID_HOME="$SDK"
export ANDROID_SDK_ROOT="$SDK"
if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  if [ -d "$SDK/ndk" ]; then
    ANDROID_NDK_HOME="$(ls -d "$SDK"/ndk/* | sort | tail -1)"
  fi
fi
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME or install the NDK under \$ANDROID_HOME/ndk}"
export PATH="$SDK/platform-tools:$PATH"

command -v cargo-ndk >/dev/null || cargo install cargo-ndk --locked
rustup target add aarch64-linux-android >/dev/null

# Gradle wrapper
if [ ! -x android/gradlew ]; then
  if command -v gradle >/dev/null; then
    (cd android && gradle wrapper --gradle-version 8.7)
  else
    echo "android/gradlew missing and no system gradle; fetching Gradle 8.7" >&2
    mkdir -p /tmp/gradle-dl
    curl -fsSL -o /tmp/gradle-dl/gradle.zip https://services.gradle.org/distributions/gradle-8.7-bin.zip
    unzip -qo /tmp/gradle-dl/gradle.zip -d /tmp/gradle-dl
    (cd android && /tmp/gradle-dl/gradle-8.7/bin/gradle wrapper --gradle-version 8.7)
  fi
fi

KIND="${1:-debug}"
PROFILE=debug
CARGO_FLAGS=()
if [ "$KIND" = release ]; then
  PROFILE=release
  CARGO_FLAGS+=(--release)
fi

echo "building librugen.so ($PROFILE, arm64-v8a)"
mkdir -p android/app/src/main/jniLibs
cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs/ build -p rugen --lib "${CARGO_FLAGS[@]}"

# APK assets: motif + base data
ASSETS=android/app/src/main/assets
rm -rf "$ASSETS"
mkdir -p "$ASSETS"
cp -a motif "$ASSETS/motif"
if [ -f reference/mugen-1.1b1/data/common1.cns ]; then
  mkdir -p "$ASSETS/data"
  for f in common1.cns common.snd fightfx.air fightfx.sff fight.snd; do
    cp "reference/mugen-1.1b1/data/$f" "$ASSETS/data/"
  done
else
  echo "warning: reference/mugen-1.1b1 missing; APK has no data/ (run reference/fetch.sh mugen)" >&2
fi

cd android
if [ "$KIND" = release ]; then
  ./gradlew assembleRelease --no-daemon
  echo "APK: android/app/build/outputs/apk/release/"
else
  ./gradlew assembleDebug --no-daemon
  echo "APK: android/app/build/outputs/apk/debug/app-debug.apk"
fi
