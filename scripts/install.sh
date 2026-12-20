#!/usr/bin/env bash
# KompozR's installer for Linux and macOS: what building and running a KompozR app needs (Rust's toolchain through
# rustup, the targets you want, the system's packages), KompozR itself (this checkout, or a clone of it), the kompoz
# tool (`cargo xtask tool install`: the revision KompozR pins), then a new app (`kompoz new`). Its messages are English or Turkish, as your locale (LC_ALL, LC_MESSAGES, LANG) is.
# Every step asks first; what needs root is printed in full and run with sudo only after you say yes.
#
#   scripts/install.sh [--check] [new's options: <name> [--kotlin|--rust] [--path <dir>] [--android] [--web] …]
#   bash <(curl -fsSL https://raw.githubusercontent.com/kasimtmc/KompozR/main/scripts/install.sh)
#
# --check: only says what is there and what is missing (and the commands that would install it); changes nothing.
set -euo pipefail

locale="${LC_ALL:-${LC_MESSAGES:-${LANG:-en}}}"
if [[ $locale == tr* ]]; then lang=tr; else lang=en; fi
# A message in the user's language: msg "English" "Türkçe".
msg() { if [[ $lang == tr ]]; then printf '%s\n' "$2"; else printf '%s\n' "$1"; fi; }
# A question answered yes or no (no by default); false where there is no one to answer.
ask() {
  local answer
  if [[ $lang == tr ]]; then printf '%s [e/H] ' "$2" >&2; else printf '%s [y/N] ' "$1" >&2; fi
  read -r answer || return 1
  case "${answer,,}" in y | yes | e | evet) return 0 ;; *) return 1 ;; esac
}
have() { command -v "$1" >/dev/null 2>&1; }

check_only=0
new_args=()
for arg in "$@"; do
  case "$arg" in
    --check) check_only=1 ;;
    -h | --help)
      msg "usage: scripts/install.sh [--check] [<name> [--kotlin|--rust] [--path <dir>] [--android] [--web] [--git] [--id <id>]]" \
        "kullanım: scripts/install.sh [--check] [<ad> [--kotlin|--rust] [--path <klasör>] [--android] [--web] [--git] [--id <kimlik>]]"
      exit 0 ;;
    *) new_args+=("$arg") ;;
  esac
done

# Runs a command after saying it; one that needs root (sudo first) is asked for, every time, never run silently.
run() {
  printf '  $ %s\n' "$*"
  if ((check_only)); then return 0; fi
  if [[ ${1:-} == sudo ]]; then
    ask "Run this as root (sudo)?" "Bu komut root olarak (sudo) çalıştırılsın mı?" || {
      msg "Skipped. Run it yourself when you want." "Atlandı. İstediğinizde kendiniz çalıştırın."
      return 1
    }
  fi
  "$@"
}

missing=0
msg "KompozR installer" "KompozR kurucusu"
os="$(uname -s)"
case "$os" in
  Linux | Darwin) ;;
  *) msg "This script is for Linux and macOS; on Windows use scripts/install.ps1." \
       "Bu betik Linux ve macOS içindir; Windows'ta scripts/install.ps1'i kullanın."; exit 1 ;;
esac

# ---- The system's packages -------------------------------------------------------------------------------------
# Building: a C linker (cc), git, curl. Running (Linux): the Vulkan loader and Mesa's drivers (lavapipe draws where
# there's no GPU), xkbcommon, Wayland's and X11's client libraries, fontconfig and a font, libcurl (images by URL).
sudo=(sudo)
[[ $EUID == 0 ]] && sudo=()
if [[ $os == Linux ]]; then
  if have apt-get; then
    pm=apt
    pkgs=(build-essential git curl libvulkan1 mesa-vulkan-drivers libxkbcommon0 libxkbcommon-x11-0 libwayland-client0
      libwayland-cursor0 libx11-6 libx11-xcb1 libxi6 libxcursor1 libxrandr2 libxext6 libfontconfig1 fonts-dejavu-core
      libcurl4)
    is_installed() { dpkg-query -W -f='${Status}' "$1" 2>/dev/null | grep -q 'install ok installed'; }
    install=("${sudo[@]}" apt-get install -y)
  elif have dnf; then
    pm=dnf
    pkgs=(gcc git curl vulkan-loader mesa-vulkan-drivers libxkbcommon libxkbcommon-x11 libwayland-client libwayland-cursor
      libX11 libX11-xcb libXi libXcursor libXrandr libXext fontconfig dejavu-sans-fonts libcurl)
    is_installed() { rpm -q "$1" >/dev/null 2>&1; }
    install=("${sudo[@]}" dnf install -y)
  elif have pacman; then
    pm=pacman
    pkgs=(base-devel git curl vulkan-icd-loader vulkan-swrast libxkbcommon libxkbcommon-x11 wayland libx11 libxi
      libxcursor libxrandr libxext fontconfig ttf-dejavu curl)
    is_installed() { pacman -Q "$1" >/dev/null 2>&1; }
    install=("${sudo[@]}" pacman -S --needed)
  elif have zypper; then
    pm=zypper
    pkgs=(gcc git curl libvulkan1 Mesa-vulkan-device-select libvulkan_lvp libxkbcommon0 libxkbcommon-x11-0 libwayland-client0
      libwayland-cursor0 libX11-6 libX11-xcb1 libXi6 libXcursor1 libXrandr2 libXext6 fontconfig dejavu-fonts libcurl4)
    is_installed() { rpm -q "$1" >/dev/null 2>&1; }
    install=("${sudo[@]}" zypper install -y)
  else
    pm=''
  fi
  if [[ -z $pm ]]; then
    msg "No package manager known here (apt, dnf, pacman, zypper): install a C compiler, git, curl, the Vulkan loader and Mesa's Vulkan drivers, xkbcommon, Wayland's and X11's client libraries, fontconfig and libcurl yourself." \
      "Bilinen bir paket yöneticisi yok (apt, dnf, pacman, zypper): bir C derleyicisi, git, curl, Vulkan yükleyicisi ve Mesa'nın Vulkan sürücüleri, xkbcommon, Wayland ve X11 istemci kütüphaneleri, fontconfig ve libcurl'ü kendiniz kurun."
  else
    absent=()
    for p in "${pkgs[@]}"; do is_installed "$p" || absent+=("$p"); done
    if ((${#absent[@]} == 0)); then
      msg "System packages ($pm): all there." "Sistem paketleri ($pm): hepsi kurulu."
    else
      missing=1
      msg "System packages ($pm) missing: ${absent[*]}" "Eksik sistem paketleri ($pm): ${absent[*]}"
      if [[ $pm == apt ]]; then run "${sudo[@]}" apt-get update || true; fi
      run "${install[@]}" "${absent[@]}" || true
    fi
  fi
else
  if xcode-select -p >/dev/null 2>&1; then
    msg "Xcode's command line tools: there." "Xcode komut satırı araçları: kurulu."
  else
    missing=1
    msg "Xcode's command line tools (the linker, git) are missing." "Xcode komut satırı araçları (bağlayıcı, git) eksik."
    if ((!check_only)) && ask "Install them (macOS asks in a window of its own)?" "Kurulsun mu (macOS kendi penceresinde soracak)?"; then
      xcode-select --install || true
      msg "Run this script again when they are installed." "Kurulum bitince bu betiği yeniden çalıştırın."
      exit 0
    fi
  fi
fi

# ---- Rust --------------------------------------------------------------------------------------------------------
if [[ -f $HOME/.cargo/env ]]; then
  # shellcheck disable=SC1091
  . "$HOME/.cargo/env"
fi
if have rustup; then
  msg "rustup: $(rustup --version 2>/dev/null | head -n 1)" "rustup: $(rustup --version 2>/dev/null | head -n 1)"
  if ! rustup toolchain list | grep -q '^stable'; then
    missing=1
    msg "Rust's stable toolchain is missing." "Rust'ın kararlı (stable) araç zinciri eksik."
    if ((check_only)) || ask "Install it (rustup)?" "Kurulsun mu (rustup)?"; then run rustup toolchain install stable --profile minimal -c clippy,rustfmt; fi
  fi
else
  missing=1
  msg "Rust (rustup) is missing. It installs into your home folder (~/.rustup, ~/.cargo), without root." \
    "Rust (rustup) eksik. Ev klasörünüze kurulur (~/.rustup, ~/.cargo), root gerekmez."
  if ((check_only)) || ask "Download and run rustup's installer from https://sh.rustup.rs?" "rustup kurucusu https://sh.rustup.rs adresinden indirilip çalıştırılsın mı?"; then
    printf '  $ %s\n' "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable"
    if ((!check_only)); then
      curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
      # shellcheck disable=SC1091
      . "$HOME/.cargo/env"
    fi
  fi
fi

# The targets: Android's (phones, emulators) and the web's (a nightly with std's sources: KompozR's web build rebuilds
# std with unwinding). Only where asked.
if have rustup && ((!check_only)); then
  if ask "Build for Android too (Rust's aarch64 and x86_64 Android targets, cargo-ndk; the Android SDK and NDK are yours to install)?" \
    "Android için de derlensin mi (Rust'ın aarch64 ve x86_64 Android hedefleri, cargo-ndk; Android SDK ve NDK'yı siz kurarsınız)?"; then
    run rustup target add aarch64-linux-android x86_64-linux-android
    run cargo install cargo-ndk --locked
  fi
  if ask "Build for the web too (a nightly toolchain with rust-src and wasm32-unknown-unknown)?" \
    "Web için de derlensin mi (rust-src ve wasm32-unknown-unknown ile bir nightly araç zinciri)?"; then
    run rustup toolchain install nightly --profile minimal -c rust-src -t wasm32-unknown-unknown
  fi
fi

# ---- KompozR -----------------------------------------------------------------------------------------------------
is_kompozr() { [[ -f $1/Cargo.toml && -f $1/xtask/src/tool.rs ]]; }
here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." 2>/dev/null && pwd || true)"
if [[ -n $here ]] && is_kompozr "$here"; then
  kompozr="$here"
elif is_kompozr "$PWD"; then
  kompozr="$PWD"
else
  kompozr="${KOMPOZR_DIR:-$HOME/KompozR}"
  if ! is_kompozr "$kompozr"; then
    missing=1
    msg "KompozR isn't here yet: it is cloned into $kompozr (KOMPOZR_DIR chooses another folder)." \
      "KompozR henüz yok: $kompozr klasörüne klonlanır (başka klasör için KOMPOZR_DIR)."
    if ((check_only)); then
      printf '  $ %s\n' "git clone https://github.com/kasimtmc/KompozR.git $kompozr"
    elif ask "Clone it with git?" "git ile klonlansın mı?"; then
      run git clone https://github.com/kasimtmc/KompozR.git "$kompozr"
    else
      exit 1
    fi
  fi
fi
msg "KompozR: $kompozr" "KompozR: $kompozr"

if ((check_only)); then
  if ((missing)); then msg "Something is missing (above)." "Eksikler var (yukarıda)."; exit 1; fi
  msg "Everything is there." "Her şey hazır."
  exit 0
fi

# ---- A new app ---------------------------------------------------------------------------------------------------
if ((${#new_args[@]} == 0)); then
  ask "Make a new app now?" "Şimdi yeni bir uygulama oluşturulsun mu?" || exit 0
  while true; do
    if [[ $lang == tr ]]; then printf 'Uygulamanın adı (küçük harf, rakam, - ve _): ' >&2; else printf "The app's name (lowercase letters, digits, - and _): " >&2; fi
    read -r name || exit 1
    [[ $name =~ ^[a-z][a-z0-9_-]*$ ]] && break
    msg "Not a name Cargo takes." "Cargo'nun kabul ettiği bir ad değil."
  done
  new_args=("$name")
  if ask "Write its UI in Rust's syntax rather than Kotlin's?" "Arayüzü Kotlin yerine Rust sözdizimiyle mi yazılsın?"; then new_args+=(--rust); fi
  if [[ $lang == tr ]]; then printf 'Hangi klasörde oluşturulsun? [%s] ' "$PWD" >&2; else printf 'In which folder? [%s] ' "$PWD" >&2; fi
  read -r where || exit 1
  new_args+=(--path "${where:-$PWD}")
  if ask "With its Android project?" "Android projesiyle birlikte mi?"; then new_args+=(--android); fi
fi
# (the app's folder relative to where this was run, not to KompozR's)
for i in "${!new_args[@]}"; do
  if [[ ${new_args[$i]} == --path && -n ${new_args[$((i + 1))]:-} && ${new_args[$((i + 1))]} != /* ]]; then
    new_args[i + 1]="$PWD/${new_args[$((i + 1))]}"
  fi
done
has_path=0
for a in "${new_args[@]}"; do [[ $a == --path ]] && has_path=1; done
((has_path)) || new_args+=(--path "$PWD")
# (the kompoz tool, which makes the app: KompozR's xtask runs it, KompozR taken from this checkout)
if ! command -v kompoz >/dev/null && [[ ! -x ${CARGO_HOME:-$HOME/.cargo}/bin/kompoz ]]; then
  if ask "Install the kompoz tool (cargo install, the revision KompozR pins)?" "kompoz aracı kurulsun mu (cargo install, KompozR'ın sabitlediği sürüm)?"; then
    run cargo run --manifest-path "$kompozr/xtask/Cargo.toml" -- tool install
  else
    exit 1
  fi
fi
run cargo run --manifest-path "$kompozr/xtask/Cargo.toml" -- new "${new_args[@]}"
msg "Done. In the app's folder: kompoz dev (or cargo run)" "Bitti. Uygulamanın klasöründe: kompoz dev (ya da cargo run)"
