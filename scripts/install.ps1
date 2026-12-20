# KompozR's installer for Windows: what building and running a KompozR app needs (Rust's toolchain through rustup,
# Visual Studio's C++ build tools for its linker, git, the targets you want), KompozR itself (this checkout, or a
# clone of it), the kompoz tool (`cargo xtask tool install`), then a new app (`kompoz new`). Its messages are English
# or Turkish, as Windows' display language (or LANG) is. Every step asks first; an installer that needs an
# administrator shows Windows' own prompt.
#
#   powershell -ExecutionPolicy Bypass -File scripts\install.ps1 [-Check] [new's options: <name> [--rust] …]
#
# -Check: only says what is there and what is missing (and the commands that would install it); changes nothing.

param(
    [switch]$Check,
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$NewArgs = @()
)

$ErrorActionPreference = 'Stop'
$culture = (Get-UICulture).TwoLetterISOLanguageName
$tr = ($culture -eq 'tr') -or ("$env:LANG" -like 'tr*')

function Msg([string]$En, [string]$Tr) { if ($script:tr) { Write-Host $Tr } else { Write-Host $En } }

# A question answered yes or no (no by default).
function Ask([string]$En, [string]$Tr) {
    $prompt = if ($script:tr) { "$Tr [e/H]" } else { "$En [y/N]" }
    $answer = Read-Host $prompt
    return @('y', 'yes', 'e', 'evet') -contains "$answer".Trim().ToLowerInvariant()
}

function Have([string]$Name) { return [bool](Get-Command $Name -ErrorAction SilentlyContinue) }

# Says a command, then runs it (not with -Check).
function Run([string]$Program, [string[]]$Arguments) {
    Write-Host "  > $Program $($Arguments -join ' ')"
    if ($script:Check) { return $true }
    & $Program @Arguments | Out-Host
    return ($LASTEXITCODE -eq 0)
}

$missing = $false
Msg 'KompozR installer' 'KompozR kurucusu'
$winget = Have 'winget'

# ---- Visual Studio's C++ build tools (the MSVC linker Rust's Windows target links with) --------------------------
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vc = $null
if (Test-Path $vswhere) {
    $vc = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
}
if ($vc) {
    Msg "Visual Studio's C++ build tools: $vc" "Visual Studio C++ derleme araçları: $vc"
} else {
    $missing = $true
    Msg "Visual Studio's C++ build tools (the linker) are missing." "Visual Studio C++ derleme araçları (bağlayıcı) eksik."
    $vsArgs = @('install', '--id', 'Microsoft.VisualStudio.2022.BuildTools', '-e', '--override',
        '--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended')
    if (-not $winget) {
        Msg 'Install them from https://visualstudio.microsoft.com/visual-cpp-build-tools/ ("Desktop development with C++").' `
            'https://visualstudio.microsoft.com/visual-cpp-build-tools/ adresinden kurun ("C++ ile masaüstü geliştirme").'
    } elseif ($Check -or (Ask 'Install them with winget (Windows asks for an administrator)?' 'winget ile kurulsun mu (Windows yönetici izni isteyecek)?')) {
        [void](Run 'winget' $vsArgs)
    }
}

# ---- git -----------------------------------------------------------------------------------------------------------
if (Have 'git') {
    Msg "git: $(git --version)" "git: $(git --version)"
} else {
    $missing = $true
    Msg 'git is missing.' 'git eksik.'
    if ($winget -and ($Check -or (Ask 'Install Git for Windows with winget?' 'Git for Windows winget ile kurulsun mu?'))) {
        [void](Run 'winget' @('install', '--id', 'Git.Git', '-e'))
        $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
    }
}

# ---- Rust ----------------------------------------------------------------------------------------------------------
$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if ((Test-Path $cargoBin) -and -not (($env:Path -split ';') -contains $cargoBin)) { $env:Path = "$cargoBin;$env:Path" }
if (Have 'rustup') {
    Msg "rustup: $(rustup --version 2>$null | Select-Object -First 1)" "rustup: $(rustup --version 2>$null | Select-Object -First 1)"
    if (-not (rustup toolchain list | Select-String -Pattern '^stable' -Quiet)) {
        $missing = $true
        Msg "Rust's stable toolchain is missing." "Rust'ın kararlı (stable) araç zinciri eksik."
        if ($Check -or (Ask 'Install it (rustup)?' 'Kurulsun mu (rustup)?')) {
            [void](Run 'rustup' @('toolchain', 'install', 'stable', '--profile', 'minimal', '-c', 'clippy,rustfmt'))
        }
    }
} else {
    $missing = $true
    Msg 'Rust (rustup) is missing. It installs for you alone (%USERPROFILE%\.rustup, .cargo), without an administrator.' `
        'Rust (rustup) eksik. Yalnızca sizin için kurulur (%USERPROFILE%\.rustup, .cargo), yönetici gerekmez.'
    if ($Check -or (Ask "Download rustup-init.exe from https://win.rustup.rs and run it?" "rustup-init.exe https://win.rustup.rs adresinden indirilip çalıştırılsın mı?")) {
        $arch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'aarch64' } else { 'x86_64' }
        $init = Join-Path $env:TEMP 'rustup-init.exe'
        Write-Host "  > Invoke-WebRequest https://win.rustup.rs/$arch -OutFile $init"
        if (-not $Check) {
            Invoke-WebRequest -Uri "https://win.rustup.rs/$arch" -OutFile $init -UseBasicParsing
            [void](Run $init @('-y', '--default-toolchain', 'stable'))
            Remove-Item $init -ErrorAction SilentlyContinue
            $env:Path = "$cargoBin;$env:Path"
        }
    }
}

# The targets: Android's and the web's, only where asked.
if ((Have 'rustup') -and -not $Check) {
    if (Ask "Build for Android too (Rust's Android targets, cargo-ndk; the Android SDK and NDK are yours to install)?" `
            'Android için de derlensin mi (Rust Android hedefleri, cargo-ndk; Android SDK ve NDK''yı siz kurarsınız)?') {
        [void](Run 'rustup' @('target', 'add', 'aarch64-linux-android', 'x86_64-linux-android'))
        [void](Run 'cargo' @('install', 'cargo-ndk', '--locked'))
    }
    if (Ask 'Build for the web too (a nightly toolchain with rust-src and wasm32-unknown-unknown)?' `
            'Web için de derlensin mi (rust-src ve wasm32-unknown-unknown ile bir nightly araç zinciri)?') {
        [void](Run 'rustup' @('toolchain', 'install', 'nightly', '--profile', 'minimal', '-c', 'rust-src', '-t', 'wasm32-unknown-unknown'))
    }
}

# ---- KompozR -------------------------------------------------------------------------------------------------------
function Is-KompozR([string]$Dir) { return (Test-Path (Join-Path $Dir 'Cargo.toml')) -and (Test-Path (Join-Path $Dir 'xtask\src\tool.rs')) }
$here = Split-Path -Parent $PSScriptRoot
if ($here -and (Is-KompozR $here)) {
    $kompozr = $here
} elseif (Is-KompozR (Get-Location).Path) {
    $kompozr = (Get-Location).Path
} else {
    $kompozr = if ($env:KOMPOZR_DIR) { $env:KOMPOZR_DIR } else { Join-Path $env:USERPROFILE 'KompozR' }
    if (-not (Is-KompozR $kompozr)) {
        $missing = $true
        Msg "KompozR isn't here yet: it is cloned into $kompozr (KOMPOZR_DIR chooses another folder)." `
            "KompozR henüz yok: $kompozr klasörüne klonlanır (başka klasör için KOMPOZR_DIR)."
        if ($Check) {
            Write-Host "  > git clone https://github.com/kasimtmc/KompozR.git $kompozr"
        } elseif (Ask 'Clone it with git?' 'git ile klonlansın mı?') {
            if (-not (Run 'git' @('clone', 'https://github.com/kasimtmc/KompozR.git', $kompozr))) { exit 1 }
        } else {
            exit 1
        }
    }
}
Msg "KompozR: $kompozr" "KompozR: $kompozr"

if ($Check) {
    if ($missing) { Msg 'Something is missing (above).' 'Eksikler var (yukarıda).'; exit 1 }
    Msg 'Everything is there.' 'Her şey hazır.'
    exit 0
}

# ---- A new app -----------------------------------------------------------------------------------------------------
if ($NewArgs.Count -eq 0) {
    if (-not (Ask 'Make a new app now?' 'Şimdi yeni bir uygulama oluşturulsun mu?')) { exit 0 }
    while ($true) {
        $name = if ($tr) { Read-Host 'Uygulamanın adı (küçük harf, rakam, - ve _)' } else { Read-Host "The app's name (lowercase letters, digits, - and _)" }
        if ($name -cmatch '^[a-z][a-z0-9_-]*$') { break }
        Msg 'Not a name Cargo takes.' 'Cargo''nun kabul ettiği bir ad değil.'
    }
    $NewArgs = @($name)
    if (Ask "Write its UI in Rust's syntax rather than Kotlin's?" 'Arayüzü Kotlin yerine Rust sözdizimiyle mi yazılsın?') { $NewArgs += '--rust' }
    $cwd = (Get-Location).Path
    $where = if ($tr) { Read-Host "Hangi klasörde oluşturulsun? [$cwd]" } else { Read-Host "In which folder? [$cwd]" }
    if (-not $where) { $where = $cwd }
    $NewArgs += @('--path', $where)
    if (Ask 'With its Android project?' 'Android projesiyle birlikte mi?') { $NewArgs += '--android' }
}
# (the app's folder relative to where this was run, not to KompozR's)
for ($i = 0; $i -lt $NewArgs.Count - 1; $i++) {
    if ($NewArgs[$i] -eq '--path' -and -not [System.IO.Path]::IsPathRooted($NewArgs[$i + 1])) {
        $NewArgs[$i + 1] = Join-Path (Get-Location).Path $NewArgs[$i + 1]
    }
}
if (-not ($NewArgs -contains '--path')) { $NewArgs += @('--path', (Get-Location).Path) }
$manifest = Join-Path $kompozr 'xtask\Cargo.toml'
# (the kompoz tool, which makes the app: KompozR's xtask runs it, KompozR taken from this checkout)
$cargoBin = Join-Path $(if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }) 'bin'
if (-not (Get-Command kompoz -ErrorAction SilentlyContinue) -and -not (Test-Path (Join-Path $cargoBin 'kompoz.exe'))) {
    if (Ask 'Install the kompoz tool (cargo install, the revision KompozR pins)?' "kompoz aracı kurulsun mu (cargo install, KompozR'ın sabitlediği sürüm)?") {
        if (-not (Run 'cargo' @('run', '--manifest-path', $manifest, '--', 'tool', 'install'))) { exit 1 }
    } else { exit 1 }
}
if (-not (Run 'cargo' (@('run', '--manifest-path', $manifest, '--', 'new') + $NewArgs))) { exit 1 }
Msg "Done. In the app's folder: kompoz dev (or cargo run)" 'Bitti. Uygulamanın klasöründe: kompoz dev (ya da cargo run)'
