# Instalador gratuito para Windows 10/11 (x64), sin certificado Authenticode.
#
# Descarga el ZIP portable oficial de la release (o usa uno local), verifica su
# SHA-256, quita la marca de Internet (Zone.Identifier) para que SmartScreen no
# bloquee los ejecutables y copia la app a %LOCALAPPDATA%\Programs\UPR Proxy.
#
# Uso:
#   powershell -ExecutionPolicy Bypass -File scripts\install-windows.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\install-windows.ps1 -Local
#   powershell -ExecutionPolicy Bypass -File scripts\install-windows.ps1 -NoOpen
#
# Variables opcionales:
#   UPR_PROXY_TAG          etiqueta concreta (p. ej. desktop-v1.2.5)
#   UPR_PROXY_LOCAL_ZIP    ruta a un upr-proxy-desktop-windows-x86_64.zip
#   UPR_PROXY_INSTALL_DIR  directorio de instalación alternativo

param(
    [switch]$Local,
    [switch]$NoOpen,
    [switch]$Help
)

$ErrorActionPreference = 'Stop'

if ($Help) {
    if ($PSCommandPath -and (Test-Path -LiteralPath $PSCommandPath)) {
        Get-Content -LiteralPath $PSCommandPath | Select-Object -First 18
    } else {
        Write-Host 'Uso: install-windows.ps1 [-Local] [-NoOpen] [-Help]'
        Write-Host 'Variables: UPR_PROXY_TAG, UPR_PROXY_LOCAL_ZIP, UPR_PROXY_INSTALL_DIR'
    }
    exit 0
}

$onWindows = ($env:OS -eq 'Windows_NT')

$Repo = 'storm2801/upr-proxy-desktop'
$ZipName = 'upr-proxy-desktop-windows-x86_64.zip'
$FolderName = 'upr-proxy-desktop-windows-x86_64'
$Tag = $env:UPR_PROXY_TAG
$LocalZip = $env:UPR_PROXY_LOCAL_ZIP

function Get-LatestTag {
    $headers = @{ 'User-Agent' = 'upr-proxy-installer' }
    if ($env:GH_TOKEN) {
        $headers['Authorization'] = "Bearer $($env:GH_TOKEN)"
    }
    $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers $headers
    if (-not $release.tag_name) {
        throw 'la release no tiene etiqueta; define UPR_PROXY_TAG=desktop-vX.Y.Z'
    }
    return $release.tag_name
}

function Find-LocalZip {
    $candidates = @()
    if ($LocalZip) { $candidates += $LocalZip }
    if ($PSScriptRoot) {
        $root = Split-Path -Parent $PSScriptRoot
        $candidates += (Join-Path $root "dist\$ZipName")
        $candidates += (Join-Path $root $ZipName)
        $candidates += (Join-Path $PSScriptRoot $ZipName)
    }
    $candidates += (Join-Path (Get-Location) "dist\$ZipName")
    $candidates += (Join-Path (Get-Location) $ZipName)
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }
    throw "no hay ZIP local ($ZipName) en dist\ ni en el directorio actual"
}

$Tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("upr-proxy-install-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $Tmp | Out-Null

try {
    if ($Local -or $LocalZip) {
        $ZipPath = Find-LocalZip
        $SumFile = Join-Path (Split-Path -Parent $ZipPath) 'SHA256SUMS.txt'
        Write-Host "==> Usando ZIP local: $ZipPath"
    } else {
        if (-not $Tag) { $Tag = Get-LatestTag }
        Write-Host "==> Descargando $Tag"
        $baseUrl = "https://github.com/$Repo/releases/download/$Tag"
        $ZipPath = Join-Path $Tmp $ZipName
        $SumFile = Join-Path $Tmp 'SHA256SUMS.txt'
        Invoke-WebRequest -Uri "$baseUrl/$ZipName" -OutFile $ZipPath -UseBasicParsing
        try {
            Invoke-WebRequest -Uri "$baseUrl/SHA256SUMS.txt" -OutFile $SumFile -UseBasicParsing
        } catch {
            Write-Warning "sin SHA256SUMS.txt para verificar"
            $SumFile = $null
        }
    }

    $zipBase = Split-Path -Leaf $ZipPath
    if ($SumFile -and (Test-Path -LiteralPath $SumFile -PathType Leaf)) {
        $expected = $null
        foreach ($line in Get-Content -LiteralPath $SumFile) {
            $parts = $line -split '\s+', 2
            if ($parts.Count -eq 2 -and $parts[1].TrimStart('*') -eq $zipBase) {
                $expected = $parts[0].ToLowerInvariant()
                break
            }
        }
        if ($expected) {
            $actual = (Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($actual -ne $expected) {
                throw "SHA-256 no coincide para $zipBase"
            }
            Write-Host '==> SHA-256 verificado'
        } else {
            Write-Warning "$zipBase no aparece en $SumFile"
        }
    } else {
        Write-Warning 'sin SHA256SUMS.txt para verificar'
    }

    $unpack = Join-Path $Tmp 'unpack'
    Expand-Archive -LiteralPath $ZipPath -DestinationPath $unpack -Force
    $source = Join-Path $unpack $FolderName
    if (-not (Test-Path -LiteralPath (Join-Path $source 'upr-proxy-desktop.exe'))) {
        throw "el ZIP no contiene $FolderName\upr-proxy-desktop.exe"
    }

    if ($env:UPR_PROXY_INSTALL_DIR) {
        $dest = $env:UPR_PROXY_INSTALL_DIR
    } else {
        $dest = Join-Path $env:LOCALAPPDATA 'Programs\UPR Proxy'
    }
    New-Item -ItemType Directory -Path $dest -Force | Out-Null

    Get-Process -Name 'upr-proxy-desktop' -ErrorAction SilentlyContinue | Stop-Process -Force

    Copy-Item -Path (Join-Path $source '*') -Destination $dest -Recurse -Force

    $exe = Join-Path $dest 'upr-proxy-desktop.exe'
    if ($onWindows) {
        # Quita la marca de Internet de todos los archivos copiados para que
        # SmartScreen no muestre "Windows protegió tu PC" al primer arranque.
        Get-ChildItem -LiteralPath $dest -Recurse -File | Unblock-File

        $startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
        if (Test-Path -LiteralPath $startMenu) {
            $shortcutPath = Join-Path $startMenu 'UPR Proxy.lnk'
            $shell = New-Object -ComObject WScript.Shell
            $shortcut = $shell.CreateShortcut($shortcutPath)
            $shortcut.TargetPath = $exe
            $shortcut.WorkingDirectory = $dest
            $shortcut.Description = 'UPR Proxy Desktop'
            $shortcut.Save()
        }
    }

    Write-Host "==> Instalado en: $dest"

    if ($onWindows) {
        try { & $exe --version } catch { Write-Verbose "No se pudo consultar la version: $_" }
        if (-not $NoOpen) {
            Start-Process -FilePath $exe -WorkingDirectory $dest
        }
    }
} finally {
    Remove-Item -LiteralPath $Tmp -Recurse -Force -ErrorAction SilentlyContinue
}
